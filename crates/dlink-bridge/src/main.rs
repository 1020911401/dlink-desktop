//! dlink-bridge — 以 shell 身份在车机上读车辆信号，通过 127.0.0.1 TCP 提供给桌面 APK。
//!
//! 读取方式（性能优先）：
//!   1. 常驻 binder 守护：`CLASSPATH=<jar> app_process /system/bin dlink.binder.Daemon`
//!      只拉起一次，之后每个信号只是一次 binder transact（几毫秒）；
//!   2. 守护起不来/中途退出时自动回落到逐条 `service call autoservice`（每次都会 fork 一个 JVM）。
//!
//! 启动（车机上，ADB shell 身份）:
//!   adb push dlink-bridge dlink-binder.jar /data/local/tmp/
//!   adb shell "chmod 755 /data/local/tmp/dlink-bridge && (/data/local/tmp/dlink-bridge >/dev/null 2>&1 &)"
//!
//! 协议：TCP 连 127.0.0.1:45678，发送任意以换行结尾的一行，服务端回一行
//!   `soc=78.0 range=85.0 charging=1 kwh=14.5 proto=CAN mode=daemon ts=1730000000 mt=... ma=... mp=1 mpos=87.5`
//!   媒体字段（mt=歌名百分号编码、ma=艺人、mp=1 播放中、mpos=秒）来自 `dumpsys media_session`，没有就不带。
//! 发 `media next|prev|play|pause|toggle\n` → 服务端执行 `input keyevent 85/87/88` 并回 `ok`（媒体控制）。
//!
//! 参数：
//!   --port 45678          监听端口
//!   --interval 1000       轮询周期（毫秒）
//!   --once                只读一次并打印到 stdout（调试）
//!   --fake                不读车机，返回固定值（测试联调）
//!   --ready-file PATH     首次成功读取后写一个文件
//!   --binder-jar PATH     常驻守护 jar（默认 /data/local/tmp/dlink-binder.jar，存在则用）
//!   --binder-cmd "CMD ARGS" 用任意命令当守护（PC 上配合 scripts/fake_binder_daemon.py 联调）
//!   --no-daemon           强制走 service call

use dlink_signals::byd::*;
use dlink_signals::model::pct_encode;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_JAR: &str = "/data/local/tmp/dlink-binder.jar";

/// 车机当前媒体信息（`dumpsys media_session` 解析出来的）
#[derive(Clone, Debug, Default, PartialEq)]
struct MediaInfo {
    title: String,
    artist: String,
    playing: bool,
    /// 播放位置（秒）
    pos: f32,
}

/// 解析 `dumpsys media_session`：找一个带 `description=`（`标题, 艺人`）的 session，
/// 以及所有 `state=PlaybackState {state=N(…), position=ms, …}`，优先 playing(3) → paused(2) → 其它。
fn parse_media_dump(text: &str) -> Option<MediaInfo> {
    fn take_state(low: &str) -> Option<i32> {
        let brace = low.find('{')?;
        let rest = &low[brace..];
        let k = rest.find("state=")?;
        let d: String = rest[k + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
        d.parse().ok()
    }
    fn take_pos(low: &str) -> Option<f32> {
        let i = low.find("position=")?;
        let d: String = low[i + 9..].chars().take_while(|c| c.is_ascii_digit()).collect();
        d.parse::<f32>().ok().map(|ms| ms / 1000.0)
    }
    fn take_desc(line: &str) -> Option<(String, String)> {
        let i = line.find("description=")?;
        let rest = line[i + 12..].trim().trim_end_matches(|c| c == ',' || c == '}' || c == ' ');
        if rest.is_empty() {
            return None;
        }
        let mut it = rest.splitn(2, ", ");
        let title = it.next()?.trim().to_string();
        let artist = it.next().unwrap_or("").trim().to_string();
        if title.is_empty() {
            return None;
        }
        Some((title, artist))
    }
    let mut desc: Option<(String, String)> = None;
    let mut states: Vec<(i32, f32)> = Vec::new();
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("playbackstate") {
            if let Some(st) = take_state(&low) {
                states.push((st, take_pos(&low).unwrap_or(0.0)));
            }
        }
        if desc.is_none() && line.contains("description=") {
            desc = take_desc(line);
        }
    }
    let (title, artist) = desc?;
    states.sort_by_key(|(st, _)| match st {
        3 => 0,
        2 => 1,
        _ => 2,
    });
    let (st, pos) = states.first().copied().unwrap_or((0, 0.0));
    Some(MediaInfo { title, artist, playing: st == 3, pos })
}

/// 媒体字段拼进状态行（无媒体 → 空串）
fn media_suffix(m: &Option<MediaInfo>) -> String {
    match m {
        Some(m) if !m.title.is_empty() => format!(
            " mt={} ma={} mp={} mpos={:.1}",
            pct_encode(&m.title),
            pct_encode(&m.artist),
            if m.playing { 1 } else { 0 },
            m.pos
        ),
        _ => String::new(),
    }
}

fn now_ts() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn apply(id: &str, v: f32, soc: &mut Option<f32>, range: &mut Option<f32>, charging: &mut Option<i32>, kwh: &mut Option<f32>) {
    match id {
        "soc" if (0.0..=100.0).contains(&v) => *soc = Some(v),
        "range" if (0.0..=2000.0).contains(&v) => *range = Some(v),
        "battery_kwh" if (0.0..=200.0).contains(&v) => *kwh = Some(v),
        "charging_state" => *charging = Some(if v.round() as i32 == 1 { 1 } else { 0 }),
        _ => {}
    }
}

fn format_line(
    proto: Protocol,
    soc: Option<f32>,
    range: Option<f32>,
    charging: Option<i32>,
    kwh: Option<f32>,
    mode: &str,
) -> String {
    let mut s = String::new();
    if let Some(v) = soc {
        s.push_str(&format!("soc={v:.2} "));
    }
    if let Some(v) = range {
        s.push_str(&format!("range={v:.1} "));
    }
    if let Some(v) = charging {
        s.push_str(&format!("charging={v} "));
    }
    if let Some(v) = kwh {
        s.push_str(&format!("kwh={v:.2} "));
    }
    s.push_str(&format!("proto={} mode={} ts={}", proto.as_str(), mode, now_ts()));
    s
}

/// 信号读取器：常驻 binder 守护优先，失败回落 `service call`。
struct Reader {
    shell: Shell,
    signals: Vec<SignalDef>,
    proto: Protocol,
    daemon: Option<BinderDaemon>,
    daemon_cmd: Option<Vec<String>>,
    daemon_jar: Option<String>,
    /// 守护失败后不再反复重试（避免每次轮询都 fork 一次检查失败的 app_process）
    daemon_disabled: bool,
    pub daemon_spawns: u32,
}

impl Reader {
    fn try_daemon(&mut self) -> bool {
        if self.daemon_disabled {
            return false;
        }
        let spawned = if let Some(cmd) = &self.daemon_cmd {
            BinderDaemon::spawn_cmd(cmd)
        } else if let Some(jar) = &self.daemon_jar {
            BinderDaemon::spawn_app_process(jar)
        } else {
            self.daemon_disabled = true;
            return false;
        };
        match spawned {
            Ok(mut d) => {
                if d.ping() {
                    self.daemon_spawns += 1;
                    self.daemon = Some(d);
                    true
                } else {
                    d.shutdown();
                    self.daemon_disabled = true;
                    eprintln!("[bridge] daemon 握手失败，回落到 service call");
                    false
                }
            }
            Err(e) => {
                self.daemon_disabled = true;
                eprintln!("[bridge] daemon 启动失败({e})，回落到 service call");
                false
            }
        }
    }

    fn read_all(&mut self) -> (String, bool) {
        let mut soc = None;
        let mut range = None;
        let mut charging = None;
        let mut kwh = None;
        if self.daemon.is_none() && (self.daemon_jar.is_some() || self.daemon_cmd.is_some()) {
            self.try_daemon();
        }
        let mut got = false;
        if let Some(dm) = self.daemon.as_mut() {
            for sig in &self.signals {
                if let Some(v) = dm.read_value(sig) {
                    got = true;
                    apply(&sig.id, v, &mut soc, &mut range, &mut charging, &mut kwh);
                }
            }
            if !dm.alive() {
                self.daemon = None;
                // 守护中途退出：下一轮先重拉一次；连续失败由 try_daemon 的握手/启动失败逻辑禁用
                eprintln!("[bridge] daemon 已退出");
            }
        }
        let mut mode = "daemon";
        if !got {
            mode = "service";
            for sig in &self.signals {
                if let Some(v) = self.shell.read_value(sig) {
                    apply(&sig.id, v, &mut soc, &mut range, &mut charging, &mut kwh);
                }
            }
        }
        (format_line(self.proto, soc, range, charging, kwh, mode), got)
    }
}

/// 只允许安装 .apk，且路径里不能有 shell 元字符（防命令注入）
fn safe_apk_path(path: &str) -> bool {
    let p = path.trim();
    p.ends_with(".apk")
        && p.len() > 4
        && p.len() < 256
        && p.starts_with('/')
        && !p.contains(|c: char| ";&|`$\"'\\\n\r ()<>*?!{}[]".contains(c))
}

fn handle(mut stream: TcpStream, shared: Arc<Mutex<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let mut req = String::new();
    let mut r = BufReader::new(&stream);
    let _ = r.read_line(&mut req);
    let req = req.trim();
    // 应用内直接更新：`install /path/to/x.apk` → shell 身份 `pm install -r`（app 进程是 u0_a*，装不了 APK）
    if let Some(path) = req.strip_prefix("install ") {
        let path = path.trim();
        if !safe_apk_path(path) {
            let _ = stream.write_all(b"err bad_path\n");
            let _ = stream.flush();
            return;
        }
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("pm install -r '{path}' 2>&1"))
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let _ = stream.write_all(b"ok\n");
            }
            Ok(o) => {
                let msg = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
                let one = msg.lines().rev().find(|l| l.contains("Failure") || l.contains("Error")).unwrap_or(msg.lines().last().unwrap_or("pm install 失败"));
                let _ = stream.write_all(format!("err {}\n", one.trim()).as_bytes());
            }
            Err(e) => {
                let _ = stream.write_all(format!("err spawn: {e}\n").as_bytes());
            }
        }
        let _ = stream.flush();
        return;
    }
    // 媒体控制：`media next|prev|play|pause|toggle` → input keyevent（shell 身份可按全局媒体键）
    if let Some(cmd) = req.strip_prefix("media ") {
        let key = match cmd.trim() {
            "next" => Some("87"),
            "prev" => Some("88"),
            "play" | "pause" | "toggle" => Some("85"),
            _ => None,
        };
        if let Some(k) = key {
            let ok = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("input keyevent {k}"))
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            let _ = stream.write_all(if ok { b"ok\n" } else { b"err\n" });
            let _ = stream.flush();
            return;
        }
    }
    let line = shared.lock().map(|g| g.clone()).unwrap_or_default();
    let _ = stream.write_all(line.as_bytes());
    let _ = stream.write_all(b"\n");
    let _ = stream.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let val = |name: &str| -> Option<String> {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
    };
    let hash = |name: &str| args.iter().any(|a| a == name);
    if hash("--help") || hash("-h") {
        println!("dlink-bridge [--port 45678] [--interval 1000] [--once] [--fake] [--ready-file PATH] [--binder-jar PATH] [--binder-cmd \"CMD\"] [--no-daemon]");
        return;
    }
    let port: u16 = val("--port").and_then(|v| v.parse().ok()).unwrap_or(45678);
    let interval: u64 = val("--interval").and_then(|v| v.parse().ok()).unwrap_or(1000);
    let fake = hash("--fake");
    let once = hash("--once");
    let ready_file = val("--ready-file");
    let no_daemon = hash("--no-daemon");

    let shell = Shell::local();
    let proto_prop = if fake { Some("CAN".to_string()) } else { shell.getprop("ro.car.protocol") };
    let protocol = proto_prop.as_deref().and_then(Protocol::parse).unwrap_or(Protocol::Can);
    let signals = signals_for(protocol);

    let daemon_cmd: Option<Vec<String>> = if no_daemon {
        None
    } else {
        val("--binder-cmd").map(|s| s.split_whitespace().map(|x| x.to_string()).collect())
    };
    let daemon_jar: Option<String> = if no_daemon {
        None
    } else if let Some(j) = val("--binder-jar") {
        Some(j)
    } else if std::path::Path::new(DEFAULT_JAR).exists() {
        Some(DEFAULT_JAR.to_string())
    } else {
        None
    };

    if !fake {
        eprintln!(
            "[bridge] protocol={} model={:?} daemon={}",
            protocol.as_str(),
            shell.getprop("ro.product.model").unwrap_or_default(),
            if daemon_cmd.is_some() { "cmd" } else if daemon_jar.is_some() { "jar" } else { "off" }
        );
    }

    if once {
        if fake {
            println!("{}", format_line(protocol, Some(78.0), Some(85.0), Some(1), Some(14.5), "fake"));
            return;
        }
        let mut reader = Reader {
            shell,
            signals,
            proto: protocol,
            daemon: None,
            daemon_cmd,
            daemon_jar,
            daemon_disabled: false,
            daemon_spawns: 0,
        };
        let t0 = Instant::now();
        let (line, _) = reader.read_all();
        println!("{line}");
        eprintln!("[bridge] once in {:.1} ms, daemon_spawns={}", t0.elapsed().as_secs_f32() * 1000.0, reader.daemon_spawns);
        if let Some(d) = reader.daemon.take() {
            d.shutdown();
        }
        return;
    }

    let shared = Arc::new(Mutex::new(String::from("proto=none ts=0")));
    // 媒体轮询（`dumpsys media_session`，2 秒一次）：解析出 歌名/艺人/播放中/位置 → 拼到状态行
    let media: Arc<Mutex<Option<MediaInfo>>> = Arc::new(Mutex::new(None));
    if !fake {
        let m2 = media.clone();
        std::thread::spawn(move || loop {
            if let Ok(out) = std::process::Command::new("sh").arg("-c").arg("dumpsys media_session 2>/dev/null").output() {
                let text = String::from_utf8_lossy(&out.stdout);
                let parsed = parse_media_dump(&text);
                if let Ok(mut g) = m2.lock() {
                    *g = parsed;
                }
            }
            std::thread::sleep(Duration::from_millis(2000));
        });
    }
    if !fake {
        let shared = shared.clone();
        let media_for_poll = media.clone();
        std::thread::spawn(move || {
            let mut reader = Reader {
                shell,
                signals,
                proto: protocol,
                daemon: None,
                daemon_cmd,
                daemon_jar,
                daemon_disabled: false,
                daemon_spawns: 0,
            };
            let mut wrote_ready = false;
            let mut last_ok: Option<Instant> = None;
            let mut last_report = Instant::now();
            loop {
                let t0 = Instant::now();
                let (line, got) = reader.read_all();
                let us = t0.elapsed().as_micros();
                if got {
                    let ms = media_suffix(&media_for_poll.lock().ok().and_then(|g| g.clone()));
                    if let Ok(mut g) = shared.lock() {
                        *g = format!("{line}{ms}");
                    }
                    last_ok = Some(Instant::now());
                    if let Some(p) = &ready_file {
                        if !wrote_ready {
                            let _ = std::fs::write(p, &line);
                            wrote_ready = true;
                        }
                    }
                } else if let Some(t) = last_ok {
                    if t.elapsed() > Duration::from_secs(15) {
                        if let Ok(mut g) = shared.lock() {
                            *g = format!("proto=none ts={}", now_ts());
                        }
                    }
                }
                if last_report.elapsed() > Duration::from_secs(60) {
                    eprintln!(
                        "[bridge] mode={} read_all={:.1} ms daemon_spawns={}",
                        if reader.daemon.is_some() { "daemon" } else { "service" },
                        us as f32 / 1000.0,
                        reader.daemon_spawns
                    );
                    last_report = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(interval));
            }
        });
    }

    let addr = format!("127.0.0.1:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[bridge] bind {addr} failed: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("[bridge] listening on {addr} ({} table, {} ms)", protocol.as_str(), interval);
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let shared = shared.clone();
                std::thread::spawn(move || handle(s, shared));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dlink_signals::model::{pct_decode, pct_encode};

    const DUMP_PLAYING: &str = "MEDIA SESSION SERVICE (dumpsys media_session)\n\
  com.android.bluetooth (pid=1234)\n\
    Media session: ...\n\
    state=PlaybackState {state=3(PLAYING), position=87000, buffered position=120000, speed=1.0, updated=99, actions=100, error code=0, custom actions=[], active item id=-1, queue id=null}\n\
    metadata: size=10, description=一路向北, 周杰伦\n";

    const DUMP_PAUSED: &str = "  state=PlaybackState {state=2(PAUSED), position=43000, speed=0.0}\n\
    metadata: size=4, description=晴天, 周杰伦\n";

    #[test]
    fn safe_apk_path_whitelist() {
        assert!(safe_apk_path("/sdcard/Android/data/com.dlink.desktop/files/update.apk"));
        assert!(safe_apk_path("/data/local/tmp/x.apk"));
        assert!(!safe_apk_path("/data/local/tmp/x.zip"));
        assert!(!safe_apk_path("/tmp/a.apk; rm -rf /"));
        assert!(!safe_apk_path("/tmp/a b.apk"));
        assert!(!safe_apk_path("relative.apk"));
        assert!(!safe_apk_path("/tmp/$x.apk"));
        assert!(!safe_apk_path(".apk"));
    }

    #[test]
    fn parse_media_dump_finds_playing_session() {
        let m = parse_media_dump(DUMP_PLAYING).expect("应解析出媒体");
        assert_eq!(m.title, "一路向北");
        assert_eq!(m.artist, "周杰伦");
        assert!(m.playing);
        assert!((m.pos - 87.0).abs() < 0.01, "pos={}", m.pos);
    }

    #[test]
    fn parse_media_dump_paused_and_empty() {
        let m = parse_media_dump(DUMP_PAUSED).expect("paused 也算");
        assert_eq!(m.title, "晴天");
        assert!(!m.playing);
        assert!(parse_media_dump("").is_none());
        assert!(parse_media_dump("no metadata here").is_none());
    }

    #[test]
    fn media_suffix_percent_encodes_cjk_and_roundtrips() {
        let m = Some(MediaInfo { title: "一路向北".into(), artist: "周杰伦".into(), playing: true, pos: 12.5 });
        let sfx = media_suffix(&m);
        assert!(sfx.contains(" mt=%E4%B8%80%E8%B7%AF%E5%90%91%E5%8C%97 "), "{sfx}");
        assert!(sfx.contains(" mp=1 "), "{sfx}");
        assert!(sfx.contains(" mpos=12.5"), "{sfx}");
        // 每个 token 都是 key=value，值里没有空格（否则 app 的 split_whitespace 会切碎）
        assert!(sfx.split_whitespace().all(|t| t.contains('=') && t.len() > 2), "坏 token: {sfx}");
        assert_eq!(pct_decode("%E4%B8%80%E8%B7%AF%E5%90%91%E5%8C%97"), "一路向北");
        assert_eq!(pct_decode(&pct_encode("A B-_.~%")), "A B-_.~%");
        assert_eq!(pct_decode("A%E4%B8%80B"), "A一B");
        assert_eq!(pct_decode("100%"), "100%");
        assert!(media_suffix(&None).is_empty());
    }
}

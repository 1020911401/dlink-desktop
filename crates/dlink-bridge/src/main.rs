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
//!   `soc=78.0 range=85.0 charging=1 kwh=14.5 proto=CAN ts=1730000000`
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
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_JAR: &str = "/data/local/tmp/dlink-binder.jar";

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

fn handle(mut stream: TcpStream, shared: Arc<Mutex<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let mut req = String::new();
    let mut r = BufReader::new(&stream);
    let _ = r.read_line(&mut req);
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
    if !fake {
        let shared = shared.clone();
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
                    if let Ok(mut g) = shared.lock() {
                        *g = line.clone();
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

//! Real BYD DiLink signal access.
//!
//! DiLink head units expose vehicle properties through the `autoservice`
//! binder (`android.gui.BYDAutoServer`).  From a shell (ADB or on-device
//! `app_process`) a property is read with:
//!
//! ```text
//! service call autoservice 5 i32 <device> i32 <feature-id>   # int
//! service call autoservice 7 i32 <device> i32 <feature-id>   # float
//! ```
//!
//! The address table below only contains addresses that were published from
//! real head-unit captures (DiPlay / BYD-dev research).  Everything else has
//! to be probed on the car with `dlink-probe`.

use crate::model::*;
use crate::VehicleSource;
use std::process::Command;

pub const DEV_BODYWORK: u32 = 1001;
pub const DEV_POWER: u32 = 1005;
pub const DEV_CHARGING: u32 = 1009;
pub const DEV_STATISTIC: u32 = 1014;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Can,
    CanFd,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Protocol::Can => "CAN",
            Protocol::CanFd => "CANFD",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "CAN" => Some(Protocol::Can),
            "CANFD" | "CAN_FD" => Some(Protocol::CanFd),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Int,
    Float,
}

#[derive(Clone, Copy, Debug)]
pub struct SignalDef {
    /// Stable id used to map the value into [`VehicleState`].
    pub id: &'static str,
    pub name: &'static str,
    pub dev: u32,
    pub fid: u32,
    pub kind: SignalKind,
    pub unit: &'static str,
    pub verified: bool,
    pub note: &'static str,
}

impl SignalDef {
    pub fn tx(&self) -> u8 {
        match self.kind {
            SignalKind::Int => 5,
            SignalKind::Float => 7,
        }
    }
    pub fn hex(&self) -> String {
        format!("0x{:08X}", self.fid)
    }
    pub fn command(&self) -> String {
        format!("service call autoservice {} i32 {} i32 {}", self.tx(), self.dev, self.fid)
    }
}

const SOC_CAN: SignalDef = SignalDef {
    id: "soc",
    name: "电量 SOC",
    dev: DEV_STATISTIC,
    fid: 1033543720,
    kind: SignalKind::Float,
    unit: "%",
    verified: true,
    note: "CAN 协议电量百分比（float）",
};
const RANGE_CAN: SignalDef = SignalDef {
    id: "range",
    name: "纯电续航",
    dev: DEV_STATISTIC,
    fid: 1033203771,
    kind: SignalKind::Int,
    unit: "km",
    verified: true,
    note: "CAN 协议纯电续航（int）",
};
const CHARGING_CAN: SignalDef = SignalDef {
    id: "charging_state",
    name: "充电状态 BMS",
    dev: DEV_CHARGING,
    fid: 876611608,
    kind: SignalKind::Int,
    unit: "-",
    verified: true,
    note: "CAN 协议 BMS 状态，1=充电中",
};
const SOC_CANFD: SignalDef = SignalDef {
    id: "soc",
    name: "电量 SOC",
    dev: DEV_STATISTIC,
    fid: 1246777400,
    kind: SignalKind::Float,
    unit: "%",
    verified: true,
    note: "CANFD 协议电量百分比（float）",
};
const RANGE_CANFD: SignalDef = SignalDef {
    id: "range",
    name: "纯电续航",
    dev: DEV_STATISTIC,
    fid: 1246765118,
    kind: SignalKind::Int,
    unit: "km",
    verified: true,
    note: "CANFD 协议纯电续航（int）",
};
const KWH_CANFD: SignalDef = SignalDef {
    id: "battery_kwh",
    name: "剩余电量",
    dev: DEV_POWER,
    fid: 882901008,
    kind: SignalKind::Float,
    unit: "kWh",
    verified: true,
    note: "CANFD 协议动力电池剩余电量（float）",
};
const CHARGING_CANFD: SignalDef = SignalDef {
    id: "charging_state",
    name: "充电状态 BMS",
    dev: DEV_CHARGING,
    fid: 876609560,
    kind: SignalKind::Int,
    unit: "-",
    verified: true,
    note: "CANFD 协议 BMS 状态，1=充电中",
};

/// Address table for the given CAN protocol.
pub fn signals_for(p: Protocol) -> Vec<SignalDef> {
    match p {
        Protocol::Can => vec![SOC_CAN, RANGE_CAN, CHARGING_CAN],
        Protocol::CanFd => vec![SOC_CANFD, RANGE_CANFD, KWH_CANFD, CHARGING_CANFD],
    }
}

// ---------------------------------------------------------------------------
// Parcel parsing
// ---------------------------------------------------------------------------

fn hex_word(tok: &str) -> Option<u32> {
    if tok.len() == 8 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(tok, 16).ok()
    } else {
        None
    }
}

/// Extract the 32-bit words of a `service call` reply.
///
/// Output looks like:
/// ```text
/// Result: Parcel(
///   0x00000000: 00000000 00000001 3f800000 '........'
/// )
/// ```
/// Word 0 is the binder status, word 1 is the returned value / payload.
pub fn parse_parcel_words(out: &str) -> Vec<u32> {
    let mut words = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        let Some((_addr, rest)) = line.split_once(':') else {
            continue;
        };
        if !line.starts_with("0x") {
            continue;
        }
        // Drop the ASCII dump part after the last quote.
        let payload = rest.split('\'').next().unwrap_or(rest);
        for tok in payload.split_whitespace() {
            if let Some(w) = hex_word(tok) {
                words.push(w);
            }
        }
    }
    words
}

/// First payload word (skip the binder status word); `None` when the reply is
/// an exception (`Result: Parcel(00000000 ...)` with status != 0 or empty).
pub fn reply_i32(out: &str) -> Option<i32> {
    let words = parse_parcel_words(out);
    if words.len() < 2 || words[0] != 0 {
        return None;
    }
    Some(words[1] as i32)
}

pub fn reply_f32(out: &str) -> Option<f32> {
    reply_i32(out).map(|v| f32::from_bits(v as u32))
}

// ---------------------------------------------------------------------------
// Shell runner
// ---------------------------------------------------------------------------

/// Where `service call` is executed: on the head unit itself (`local`) or
/// through a PC-tethered `adb -s <serial> shell`.
#[derive(Clone, Debug)]
pub struct Shell {
    pub runner: Vec<String>,
    pub timeout_ms: u64,
}

impl Shell {
    pub fn local() -> Self {
        Self { runner: Vec::new(), timeout_ms: 4000 }
    }
    pub fn adb(serial: Option<&str>) -> Self {
        let mut runner = vec!["adb".to_string()];
        if let Some(s) = serial {
            if !s.is_empty() {
                runner.push("-s".into());
                runner.push(s.into());
            }
        }
        runner.push("shell".into());
        Self { runner, timeout_ms: 8000 }
    }

    pub fn run(&self, args: &[String]) -> Option<String> {
        let mut cmd = if let Some((prog, rest)) = self.runner.split_first() {
            let mut c = Command::new(prog);
            c.args(rest);
            c
        } else {
            Command::new(&args[0])
        };
        let tail: &[String] = if self.runner.is_empty() { &args[1..] } else { args };
        cmd.args(tail);
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    }

    pub fn getprop(&self, key: &str) -> Option<String> {
        let args = vec!["getprop".to_string(), key.to_string()];
        self.run(&args).map(|s| s.trim().to_string())
    }

    pub fn service_call(&self, tx: u8, dev: u32, fid: u32) -> Option<String> {
        let args = vec![
            "service".to_string(),
            "call".to_string(),
            "autoservice".to_string(),
            tx.to_string(),
            "i32".to_string(),
            dev.to_string(),
            "i32".to_string(),
            fid.to_string(),
        ];
        self.run(&args)
    }

    pub fn read_value(&self, sig: &SignalDef) -> Option<f32> {
        let out = self.service_call(sig.tx(), sig.dev, sig.fid)?;
        match sig.kind {
            SignalKind::Int => reply_i32(&out).map(|v| v as f32),
            SignalKind::Float => reply_f32(&out),
        }
    }
}

/// Probe one address, returning the raw reply and the decoded value.
pub struct ProbeResult {
    pub def: SignalDef,
    pub raw: Option<String>,
    pub value: Option<f32>,
}

pub fn probe_signal(shell: &Shell, sig: SignalDef) -> ProbeResult {
    let raw = shell.service_call(sig.tx(), sig.dev, sig.fid);
    let value = raw.as_deref().and_then(|out| match sig.kind {
        SignalKind::Int => reply_i32(out).map(|v| v as f32),
        SignalKind::Float => reply_f32(out),
    });
    ProbeResult { def: sig, raw, value }
}

/// Detect `ro.car.protocol`; `None` when unreadable.
pub fn detect_protocol(shell: &Shell) -> Option<Protocol> {
    shell.getprop("ro.car.protocol").as_deref().and_then(Protocol::parse)
}

// ---------------------------------------------------------------------------
// AdbSource: live VehicleState from a real head unit
// ---------------------------------------------------------------------------

pub struct AdbSource {
    pub shell: Shell,
    pub protocol: Protocol,
    pub signals: Vec<SignalDef>,
    /// 界面显示用的来源前缀："ADB"(PC 经 adb shell) 或 "车机"(本机 service call).
    pub label: String,
    st: VehicleState,
    online: bool,
    cooldown: f32,
}

impl AdbSource {
    pub fn new(shell: Shell, protocol: Option<Protocol>) -> Self {
        let protocol = protocol.or_else(|| detect_protocol(&shell)).unwrap_or(Protocol::Can);
        let signals = signals_for(protocol);
        Self {
            shell,
            protocol,
            signals,
            label: "ADB".to_string(),
            st: VehicleState {
                fuel_valid: false,
                ..Default::default()
            },
            online: false,
            cooldown: 0.0,
        }
    }

    pub fn protocol_name(&self) -> &'static str {
        self.protocol.as_str()
    }

    /// Read every mapped signal once and fold it into the state.
    pub fn poll_once(&mut self) -> bool {
        let mut any = false;
        for sig in self.signals.clone() {
            if let Some(v) = self.shell.read_value(&sig) {
                any = true;
                match sig.id {
                    "soc" => {
                        if (0.0..=100.0).contains(&v) {
                            self.st.soc = v;
                        }
                    }
                    "range" => {
                        if (0.0..=2000.0).contains(&v) {
                            self.st.range_km = v;
                        }
                    }
                    "battery_kwh" => {
                        if (0.0..=200.0).contains(&v) && v > 0.0 {
                            self.st.battery_kwh_remaining = v;
                        }
                    }
                    "charging_state" => {
                        self.st.charging = v.round() as i32 == 1;
                    }
                    _ => {}
                }
            }
        }
        self.online = any;
        if any {
            if !self.signals.iter().any(|s| s.id == "battery_kwh") {
                self.st.battery_kwh_valid = false;
                self.st.battery_kwh_remaining = self.st.battery_kwh_total * self.st.soc / 100.0;
            }
            self.st.data_valid = true;
        }
        any
    }
}

impl VehicleSource for AdbSource {
    fn poll(&mut self, dt: f32) -> VehicleState {
        // Throttle: a real read spawns one adb process per signal (~50–150 ms).
        self.cooldown -= dt;
        if self.cooldown <= 0.0 {
            self.cooldown = 2.0;
            self.poll_once();
        }
        self.st.clone()
    }

    fn source_name(&self) -> String {
        format!("{} · {}", self.label, self.protocol.as_str())
    }

    fn online(&self) -> bool {
        self.online
    }
}

// ---------------------------------------------------------------------------
// BinderDaemon: resident `app_process` that answers `tx dev fid` lines
// ---------------------------------------------------------------------------
//
// 每次 `service call autoservice ...` 都会新拉起一个 app_process(JVM)，在宋 Pro 2022 上
// 单次 100–300 ms CPU。常驻守护只启动一次，之后每读一个信号只是一次 binder transact。
// 守护是 `dlink.binder.Daemon`（android-bridge/dlink/binder/Daemon.java 编成 dex 打包
// dist/dlink-binder.jar），协议：
//   stdin : "tx dev fid" | "ping" | "quit"
//   stdout: "<status> <hexword>" | "pong" | "noservice" | "err 00000000"

pub struct BinderDaemon {
    pub child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

impl BinderDaemon {
    /// 在车机上启动常驻守护（shell 身份）：CLASSPATH=<jar> app_process /system/bin dlink.binder.Daemon
    pub fn spawn_app_process(jar: &str) -> std::io::Result<Self> {
        use std::process::{Command, Stdio};
        let child = Command::new("/system/bin/app_process")
            .arg("/system/bin")
            .arg("dlink.binder.Daemon")
            .env("CLASSPATH", jar)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Self::from_child(child)
    }

    /// 用任意命令充当守护（PC 上用 fake 脚本联调 / 测试）。
    pub fn spawn_cmd(cmd: &[String]) -> std::io::Result<Self> {
        use std::process::{Command, Stdio};
        if cmd.is_empty() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty cmd"));
        }
        let child = Command::new(&cmd[0])
            .args(&cmd[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Self::from_child(child)
    }

    fn from_child(mut child: std::process::Child) -> std::io::Result<Self> {
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        Ok(Self { child, stdin, stdout: std::io::BufReader::new(stdout) })
    }

    fn request(&mut self, req: &str) -> Option<String> {
        use std::io::{BufRead, Write};
        self.stdin.write_all(req.as_bytes()).ok()?;
        self.stdin.write_all(b"\n").ok()?;
        self.stdin.flush().ok()?;
        let mut line = String::new();
        match self.stdout.read_line(&mut line) {
            Ok(n) if n > 0 => Some(line.trim().to_string()),
            _ => None,
        }
    }

    /// 握手：守护回 "pong" 才算可用。
    pub fn ping(&mut self) -> bool {
        matches!(self.request("ping").as_deref(), Some("pong"))
    }

    /// 一次 binder transact，返回 (status, 第一个 int 的 bits)。
    pub fn transact(&mut self, tx: u8, dev: u32, fid: u32) -> Option<(i32, u32)> {
        let reply = self.request(&format!("{tx} {dev} {fid}"))?;
        let mut it = reply.split_whitespace();
        let status: i32 = it.next()?.parse().ok()?;
        let word = u32::from_str_radix(it.next()?, 16).ok()?;
        Some((status, word))
    }

    pub fn read_value(&mut self, sig: &SignalDef) -> Option<f32> {
        let (status, word) = self.transact(sig.tx(), sig.dev, sig.fid)?;
        if status != 0 {
            return None;
        }
        Some(match sig.kind {
            SignalKind::Int => (word as i32) as f32,
            SignalKind::Float => f32::from_bits(word),
        })
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn shutdown(mut self) {
        use std::io::Write;
        let _ = self.stdin.write_all(b"quit\n");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------------------
// BridgeSource: dlink-bridge over 127.0.0.1 TCP (run by shell UID on the head unit)
// ---------------------------------------------------------------------------

pub const BRIDGE_ADDR: &str = "127.0.0.1:45678";

/// 桌面端的数据源：连车机上的 `dlink-bridge`（shell 身份读 autoservice）。
pub struct BridgeSource {
    pub addr: String,
    st: VehicleState,
    online: bool,
    cooldown: f32,
    proto: Protocol,
}

impl BridgeSource {
    pub fn new(addr: &str) -> Self {
        Self {
            addr: addr.to_string(),
            st: VehicleState { fuel_valid: false, battery_kwh_valid: false, ..Default::default() },
            online: false,
            cooldown: 0.0,
            proto: Protocol::Can,
        }
    }

    fn apply(&mut self, line: &str) -> bool {
        let mut any = false;
        let mut kwh_seen = false;
        let mut media_seen = false;
        for kv in line.split_whitespace() {
            let Some((k, v)) = kv.split_once('=') else { continue };
            match k {
                "soc" => {
                    if let Ok(f) = v.parse::<f32>() {
                        if (0.0..=100.0).contains(&f) {
                            self.st.soc = f;
                            any = true;
                        }
                    }
                }
                "range" => {
                    if let Ok(f) = v.parse::<f32>() {
                        if (0.0..=2000.0).contains(&f) {
                            self.st.range_km = f;
                            any = true;
                        }
                    }
                }
                "kwh" => {
                    if let Ok(f) = v.parse::<f32>() {
                        if (0.0..=200.0).contains(&f) {
                            self.st.battery_kwh_remaining = f;
                            kwh_seen = true;
                            any = true;
                        }
                    }
                }
                "charging" => {
                    if let Ok(i) = v.parse::<i32>() {
                        self.st.charging = i == 1;
                    }
                }
                // 媒体（bridge 的 dumpsys media_session 抓取结果；mt=标题 ma=艺人 mp=播放中 mpos=秒）
                "mt" if !v.is_empty() => {
                    self.st.media_title = Some(pct_decode(v));
                    media_seen = true;
                }
                "ma" => {
                    self.st.media_artist = Some(pct_decode(v));
                    media_seen = true;
                }
                "mp" => {
                    self.st.media_playing = Some(v == "1");
                    media_seen = true;
                }
                "mpos" => {
                    if let Ok(f) = v.parse::<f32>() {
                        self.st.media_pos_s = Some(f);
                        media_seen = true;
                    }
                }
                "proto" => {
                    if let Some(p) = Protocol::parse(v) {
                        self.proto = p;
                    }
                }
                _ => {}
            }
        }
        self.st.battery_kwh_valid = kwh_seen;
        if !media_seen {
            // 车机没在放东西（或 bridge 没抓到）：清掉，UI 回落到演示数据
            self.st.media_title = None;
            self.st.media_artist = None;
            self.st.media_playing = None;
            self.st.media_pos_s = None;
        }
        if any {
            self.st.data_valid = true;
        }
        any
    }

    fn fetch(&mut self) -> bool {
        use std::io::{BufRead, BufReader, Write};
        use std::net::{TcpStream, ToSocketAddrs};
        use std::time::Duration;
        let Ok(addrs) = self.addr.to_socket_addrs() else { return false };
        let mut ok = false;
        for a in addrs {
            if let Ok(mut s) = TcpStream::connect_timeout(&a, Duration::from_millis(400)) {
                let _ = s.set_read_timeout(Some(Duration::from_millis(700)));
                let _ = s.write_all(b"state\n");
                let mut line = String::new();
                let mut r = BufReader::new(s);
                if r.read_line(&mut line).is_ok() {
                    ok = self.apply(line.trim());
                }
                break;
            }
        }
        self.online = ok;
        if !ok {
            self.st.data_valid = false;
        }
        ok
    }
}

impl VehicleSource for BridgeSource {
    fn poll(&mut self, dt: f32) -> VehicleState {
        self.cooldown -= dt;
        if self.cooldown <= 0.0 {
            self.cooldown = 1.0;
            self.fetch();
        }
        self.st.clone()
    }

    fn source_name(&self) -> String {
        if self.online {
            format!("车桥 · {} · 本机", self.proto.as_str())
        } else {
            "车桥未连接 · 127.0.0.1".to_string()
        }
    }

    fn online(&self) -> bool {
        self.online
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_INT: &str = "Result: Parcel(\n  0x00000000: 00000000 00000044 00000000 '...D....'\n)\n";
    const SAMPLE_FLOAT: &str = "Result: Parcel(\n  0x00000000: 00000000 42820000 00000000 '....'\n)\n";
    const SAMPLE_ERR: &str = "Result: Parcel(\n  0x00000000: ffffffff 00000000 '........'\n)\n";

    #[test]
    fn parses_words() {
        let w = parse_parcel_words(SAMPLE_INT);
        assert_eq!(w, vec![0, 0x44, 0]);
    }

    #[test]
    fn parses_int_and_float() {
        assert_eq!(reply_i32(SAMPLE_INT), Some(0x44));
        // 0x42820000 = 65.0f
        assert_eq!(reply_f32(SAMPLE_FLOAT), Some(65.0));
    }

    #[test]
    fn rejects_error_parcel() {
        assert_eq!(reply_i32(SAMPLE_ERR), None);
        assert_eq!(reply_f32(SAMPLE_ERR), None);
    }

    #[test]
    fn address_table_matches_research() {
        let can = signals_for(Protocol::Can);
        let soc = can.iter().find(|s| s.id == "soc").unwrap();
        assert_eq!((soc.dev, soc.fid, soc.kind), (1014, 1033543720, SignalKind::Float));
        assert_eq!(soc.command(), "service call autoservice 7 i32 1014 i32 1033543720");
        let fd = signals_for(Protocol::CanFd);
        let socfd = fd.iter().find(|s| s.id == "soc").unwrap();
        assert_eq!(socfd.hex(), "0x4A505038");
        let range = fd.iter().find(|s| s.id == "range").unwrap();
        assert_eq!(range.hex(), "0x4A50203E");
        let kwh = fd.iter().find(|s| s.id == "battery_kwh").unwrap();
        assert_eq!((kwh.dev, kwh.hex().as_str(), kwh.kind), (1005, "0x34A00010", SignalKind::Float));
        assert_eq!(kwh.command(), "service call autoservice 7 i32 1005 i32 882901008");
        let chg = fd.iter().find(|s| s.id == "charging_state").unwrap();
        assert_eq!((chg.dev, chg.hex().as_str(), chg.tx()), (1009, "0x34400018", 5));
    }

    #[test]
    fn bridge_source_reads_tcp_line() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            let _ = r.read_line(&mut req);
            assert_eq!(req.trim(), "state");
            let _ = s.write_all(b"soc=77.50 range=83.0 charging=1 kwh=14.25 proto=CANFD ts=1\n");
        });
        let mut b = BridgeSource::new(&addr);
        assert!(!b.online());
        let st = b.poll(1.1);
        srv.join().unwrap();
        assert!(b.online());
        assert_eq!(st.soc, 77.5);
        assert_eq!(st.range_km, 83.0);
        assert!(st.charging);
        assert_eq!(st.battery_kwh_remaining, 14.25);
        assert!(st.battery_kwh_valid);
        assert!(!st.fuel_valid);
        assert!(b.source_name().contains("CANFD"));
    }

    #[test]
    fn bridge_source_parses_media_fields_and_clears_when_absent() {
        let mut b = BridgeSource::new("127.0.0.1:1");
        let any = b.apply("soc=58 range=60 mt=%E4%B8%80%E8%B7%AF%E5%90%91%E5%8C%97 ma=%E5%91%A8%E6%9D%B0%E4%BC%A6 mp=1 mpos=87.5 proto=CAN");
        assert!(any);
        let st = b.poll(0.0);
        assert_eq!(st.media_title.as_deref(), Some("一路向北"));
        assert_eq!(st.media_artist.as_deref(), Some("周杰伦"));
        assert_eq!(st.media_playing, Some(true));
        assert_eq!(st.media_pos_s, Some(87.5));
        // 下一行没带媒体字段（没在播放 / bridge 没抓到）→ 清掉
        let any2 = b.apply("soc=58 range=60 proto=CAN");
        assert!(any2);
        let st2 = b.poll(0.0);
        assert!(st2.media_title.is_none());
        assert!(st2.media_playing.is_none());
        assert!(st2.media_pos_s.is_none());
    }

    #[test]
    fn bridge_source_offline_when_nothing_listens() {
        let mut b = BridgeSource::new("127.0.0.1:1");
        let _ = b.poll(1.1);
        assert!(!b.online());
        assert!(b.source_name().contains("未连接"));
    }
}

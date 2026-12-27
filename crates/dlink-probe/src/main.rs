//! dlink-probe — 在车机上（或通过 PC 端的 `adb shell`）读取比亚迪 DiLink 车辆信号地址。
//!
//! 用法:
//!   dlink-probe                       # 自动探测协议 (ro.car.protocol)，读取该协议下已知地址
//!   dlink-probe --protocol canfd      # 强制 CANFD 地址表
//!   dlink-probe --all                 # CAN 与 CANFD 两张表都试一遍
//!   dlink-probe --serial 192.168.1.5  # 从 PC 经 adb 读取车机
//!   dlink-probe --json                # 输出 JSON
//!   dlink-probe --print-commands      # 只打印要执行的命令
//!
//! 在车机上运行需要 shell 身份（es 文件浏览器 / mt 管理器的终端 / adb shell 均可）：
//!   adb push target/aarch64-linux-android/release/dlink-probe /data/local/tmp/
//!   adb shell chmod +x /data/local/tmp/dlink-probe && adb shell /data/local/tmp/dlink-probe

use dlink_signals::byd::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // --scan：手机端（Termux/root shell）找车机：扫 /24 网段的 5555 端口，输出发现的 IP（每行一个）
    if let Some(pos) = args.iter().position(|a| a == "--scan") {
        let arg = args.get(pos + 1).cloned().unwrap_or_else(|| "auto".into());
        let port: u16 = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(5555);
        // 支持 "auto"、单个前缀 "172.16.0."，或逗号分隔的多个前缀 "172.16.0.,192.168.43."
        let prefixes: Vec<String> = if arg == "auto" {
            auto_prefixes()
        } else {
            arg.split(',').map(normalize_prefix).collect()
        };
        let found = scan_prefixes(&prefixes, port);
        for ip in &found {
            println!("{ip}");
        }
        if found.is_empty() {
            eprintln!("scan: no host with port {port} open in {}", prefixes.join(","));
            std::process::exit(1);
        }
        return;
    }

    let mut serial: Option<String> = None;
    let mut protocol: Option<Protocol> = None;
    let mut all = false;
    let mut json = false;
    let mut print_commands = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--serial" | "-s" => {
                i += 1;
                serial = args.get(i).cloned();
            }
            "--protocol" => {
                i += 1;
                let p = args.get(i).and_then(|s| Protocol::parse(s)).unwrap_or_else(|| {
                    eprintln!("未知协议: {:?}（应为 can / canfd）", args.get(i));
                    std::process::exit(2);
                });
                protocol = Some(p);
            }
            "--all" => all = true,
            "--json" => json = true,
            "--print-commands" => print_commands = true,
            "--help" | "-h" => {
                println!("dlink-probe [--serial S] [--protocol can|canfd] [--all] [--json] [--print-commands]");
                return;
            }
            other => {
                eprintln!("未知参数: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let shell = match &serial {
        Some(s) => Shell::adb(Some(s)),
        None => Shell::local(),
    };

    if print_commands {
        let list: Vec<SignalDef> = if all {
            let mut v = signals_for(Protocol::Can);
            v.extend(signals_for(Protocol::CanFd));
            v
        } else {
            signals_for(protocol.unwrap_or(Protocol::Can))
        };
        for s in list {
            println!("{}  # {} {} [{}]", s.command(), s.name, s.unit, s.hex());
        }
        return;
    }

    let detected = detect_protocol(&shell);
    let tables: Vec<Protocol> = if all {
        vec![Protocol::Can, Protocol::CanFd]
    } else {
        vec![protocol.or(detected).unwrap_or(Protocol::Can)]
    };

    if !json {
        let model = shell.getprop("ro.product.model").unwrap_or_default();
        let build = shell.getprop("ro.build.version.release").unwrap_or_default();
        let proto_prop = shell.getprop("ro.car.protocol").unwrap_or_default();
        println!("设备      : {} (Android {})", if model.is_empty() { "未知" } else { &model }, if build.is_empty() { "?" } else { &build });
        println!("ro.car.protocol: {}", if proto_prop.is_empty() { "未读到" } else { &proto_prop });
        println!("读取方式  : {}", if serial.is_some() { "adb shell" } else { "本机 service call" });
    }

    let mut results: Vec<(Protocol, ProbeResult)> = Vec::new();
    for proto in &tables {
        for sig in signals_for(*proto) {
            let r = probe_signal(&shell, sig);
            results.push((*proto, r));
        }
    }

    if json {
        println!("{{\"device\":{{\"model\":{:?},\"android\":{:?},\"protocol\":{:?}}},\"results\":[",
            shell.getprop("ro.product.model").unwrap_or_default(),
            shell.getprop("ro.build.version.release").unwrap_or_default(),
            shell.getprop("ro.car.protocol").unwrap_or_default());
        for (idx, (proto, r)) in results.iter().enumerate() {
            let comma = if idx + 1 == results.len() { "" } else { "," };
            let val = match r.value {
                Some(v) => format!("{v:.2}"),
                None => "null".into(),
            };
            println!(
                "  {{\"protocol\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"dev\":{},\"fid\":\"{}\",\"tx\":{},\"unit\":\"{}\",\"value\":{},\"ok\":{}}}{}",
                proto.as_str(), r.def.id, r.def.name, r.def.dev, r.def.hex(), r.def.tx(), r.def.unit, val,
                r.value.is_some(), comma
            );
        }
        println!("]}}");
    } else {
        println!();
        println!("{:<6} {:<16} {:<14} {:<6} {:<12} {:>10}  {}", "协议", "ID", "设备", "TX", "FeatureID", "值", "说明");
        for (proto, r) in &results {
            let val = match r.value {
                Some(v) => format!("{v:.2} {}", r.def.unit),
                None => "—".to_string(),
            };
            let note = if r.value.is_some() { r.def.note.to_string() } else { format!("读取失败/无此地址 · {}", r.def.name) };
            println!(
                "{:<6} {:<16} {:<14} {:<6} {:<12} {:>10}  {}",
                proto.as_str(), r.def.id, r.def.dev, r.def.tx(), r.def.hex(), val, note
            );
        }
        println!();
        // Derived summary for common fields.
        for proto in &tables {
            let get = |id: &str| results.iter().find(|(p, r)| p == proto && r.def.id == id).and_then(|(_, r)| r.value);
            let soc = get("soc");
            let range = get("range");
            let kwh = get("battery_kwh");
            let chg = get("charging_state");
            println!(
                "{} 汇总: SOC={} 续航={} 剩余电量={} 充电={}",
                proto.as_str(),
                soc.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "?".into()),
                range.map(|v| format!("{v:.0} km")).unwrap_or_else(|| "?".into()),
                kwh.map(|v| format!("{v:.2} kWh")).unwrap_or_else(|| "?".into()),
                chg.map(|v| if v.round() as i32 == 1 { "是" } else { "否" }).unwrap_or_else(|| "?".into()),
            );
        }
    }

    let ok = results.iter().any(|(_, r)| r.value.is_some());
    if !ok && !print_commands {
        eprintln!("没有读到任何信号：确认在车机 shell 环境下运行（adb shell / 终端以 shell 身份），或地址与该车型固件不匹配。");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// --scan：扫 /24 网段里开放 5555（无线 ADB）的主机，用于手机端找车机
// ---------------------------------------------------------------------------

fn normalize_prefix(s: &str) -> String {
    let t = s.trim().trim_end_matches('.');
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() >= 3 {
        format!("{}.{}.{}.", parts[0], parts[1], parts[2])
    } else {
        "192.168.43.".to_string()
    }
}

fn prefix_of(ip: &str) -> Option<String> {
    let parts: Vec<&str> = ip.trim().split('.').collect();
    if parts.len() == 4 {
        Some(format!("{}.{}.{}.", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !v.contains(&s) {
        v.push(s);
    }
}

fn auto_prefixes() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // ① 不需要 netlink：UDP socket connect 到一个外网地址，getsockname 就得到本机出口 IP →
    //    推出当前 Wi-Fi 所在 /24（Android 10+ 应用读不到 `ip addr`/路由表，这条能跑）
    if let Some(ip) = local_ip_via_udp() {
        if let Some(p) = prefix_of(&ip) {
            push_unique(&mut out, p);
        }
    }
    // ② 能跑 `ip` 的环境（PC / 车机 root / 旧系统）再补本机网卡
    if let Ok(o) = std::process::Command::new("ip").args(["-4", "addr"]).output() {
        let s = String::from_utf8_lossy(&o.stdout).to_string();
        for line in s.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("inet ") {
                if let Some(ip) = rest.split('/').next() {
                    if let Some(p) = prefix_of(ip) {
                        push_unique(&mut out, p);
                    }
                }
            }
        }
    }
    // 常见热点 / 车载网段兜底（车机热点、手机热点、iPhone 热点、家用路由）
    for p in ["192.168.43.", "192.168.137.", "192.168.42.", "172.20.10.", "192.168.1.", "192.168.0.", "192.168.10.", "10.0.0.", "10.10.0."] {
        push_unique(&mut out, p.to_string());
    }
    out
}

fn scan_prefixes(prefixes: &[String], port: u16) -> Vec<String> {
    use std::net::{SocketAddr, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    let mut hosts: Vec<String> = Vec::new();
    for p in prefixes {
        for i in 1..=254u8 {
            hosts.push(format!("{p}{i}"));
        }
    }
    let next = AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::<String>::new());
    let workers = 48.min(hosts.len().max(1));
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= hosts.len() {
                    break;
                }
                let ip = &hosts[i];
                if let Ok(addr) = format!("{ip}:{port}").parse::<SocketAddr>() {
                    if TcpStream::connect_timeout(&addr, Duration::from_millis(180)).is_ok() {
                        found.lock().unwrap().push(ip.clone());
                    }
                }
            });
        }
    });
    let mut v = found.into_inner().unwrap();
    v.sort();
    v
}

/// 用 libc FFI（不经过 std::net 的 DNS/解析器）拿本机出口 IPv4。
fn local_ip_via_udp() -> Option<String> {
    #[repr(C)]
    struct SockAddrIn {
        sin_family: u16,
        sin_port: u16,
        sin_addr: u32,
        sin_zero: [u8; 8],
    }
    extern "C" {
        fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
        fn connect(fd: i32, addr: *const SockAddrIn, len: u32) -> i32;
        fn getsockname(fd: i32, addr: *mut SockAddrIn, len: *mut u32) -> i32;
        fn close(fd: i32) -> i32;
    }
    unsafe {
        let fd = socket(2 /*AF_INET*/, 2 /*SOCK_DGRAM*/, 0);
        if fd < 0 {
            return None;
        }
        let dst = SockAddrIn { sin_family: 2, sin_port: 53u16.to_be(), sin_addr: u32::from_ne_bytes([8, 8, 8, 8]), sin_zero: [0; 8] };
        let mut ip: Option<String> = None;
        if connect(fd, &dst, std::mem::size_of::<SockAddrIn>() as u32) == 0 {
            let mut out = SockAddrIn { sin_family: 0, sin_port: 0, sin_addr: 0, sin_zero: [0; 8] };
            let mut len = std::mem::size_of::<SockAddrIn>() as u32;
            if getsockname(fd, &mut out, &mut len) == 0 {
                let b = out.sin_addr.to_ne_bytes();
                ip = Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]));
            }
        }
        close(fd);
        ip
    }
}

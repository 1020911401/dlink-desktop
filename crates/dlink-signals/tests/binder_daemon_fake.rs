//! 常驻 binder 守护协议端到端测试（python 假守护，不需要车机）：
//! `scripts/fake_binder_daemon.py` 按 `dlink.binder.Daemon` 的协议应答，
//! `BinderDaemon` 走真实的子进程管道 → 读值 → 校验。

use dlink_signals::byd::*;
use std::path::PathBuf;
use std::process::Command;

fn python() -> String {
    for cand in ["python", "python3"] {
        if Command::new(cand).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return cand.to_string();
        }
    }
    panic!("no python found");
}

fn fake_cmd() -> Vec<String> {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("scripts")
        .join("fake_binder_daemon.py");
    vec![python(), script.to_string_lossy().into_owned()]
}

#[test]
fn daemon_ping_and_read_can_table() {
    let mut d = BinderDaemon::spawn_cmd(&fake_cmd()).expect("spawn fake daemon");
    assert!(d.ping(), "daemon should answer pong");
    let can = signals_for(Protocol::Can);
    let get = |id: &str| can.iter().find(|s| s.id == id).copied().unwrap();
    assert_eq!(d.read_value(&get("soc")), Some(78.0));
    assert_eq!(d.read_value(&get("range")), Some(85.0));
    assert_eq!(d.read_value(&get("charging_state")), Some(1.0));
    assert!(d.alive());
    d.shutdown();
}

#[test]
fn daemon_reads_canfd_and_unknown_ids() {
    let mut d = BinderDaemon::spawn_cmd(&fake_cmd()).expect("spawn fake daemon");
    assert!(d.ping());
    let fd = signals_for(Protocol::CanFd);
    let get = |id: &str| fd.iter().find(|s| s.id == id).copied().unwrap();
    assert_eq!(d.read_value(&get("soc")), Some(79.0));
    assert_eq!(d.read_value(&get("range")), Some(90.0));
    assert_eq!(d.read_value(&get("battery_kwh")), Some(14.5));
    assert_eq!(d.read_value(&get("charging_state")), Some(1.0));
    // 未知地址：假守护回 "-1 00000000" → 必须被拒
    let bad = SignalDef { id: "x", name: "x", dev: 1014, fid: 12345, kind: SignalKind::Int, unit: "", verified: false, note: "" };
    assert_eq!(d.read_value(&bad), None);
    d.shutdown();
}

#[test]
fn daemon_handles_many_requests_fast() {
    let mut d = BinderDaemon::spawn_cmd(&fake_cmd()).expect("spawn fake daemon");
    assert!(d.ping());
    let sig = signals_for(Protocol::Can)[0];
    let t0 = std::time::Instant::now();
    for _ in 0..200 {
        assert!(d.read_value(&sig).is_some());
    }
    let el = t0.elapsed();
    // 200 次 transact 走管道应该远小于逐条 fork 的耗时（几十 ms 级）
    assert!(el.as_millis() < 3000, "200 reads took {:?}", el);
    println!("200 daemon reads in {:?}", el);
    d.shutdown();
}

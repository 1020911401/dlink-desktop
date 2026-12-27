//! End-to-end test of the ADB path: a fake `adb shell` (python script) emulates
//! `getprop` + `service call autoservice` replies, and `AdbSource` reads them
//! through the real subprocess/parsing code.

use dlink_signals::byd::*;
use dlink_signals::VehicleSource;
use std::path::PathBuf;
use std::process::Command;

const FAKE_ADB: &str = r#"
import sys
args = sys.argv[1:]
if args[:2] == ["shell", "getprop"]:
    print({"ro.car.protocol": "CAN",
           "ro.product.model": "Song Pro",
           "ro.build.version.release": "9"}.get(args[2], ""))
    sys.exit(0)
if args[:4] == ["shell", "service", "call", "autoservice"]:
    tx, dev, fid = int(args[4]), int(args[6]), int(args[8])
    table = {
        (7, 1014, 1033543720): "429c0000",   # CAN  SOC 78.0f
        (5, 1014, 1033203771): "00000055",   # CAN  range 85
        (5, 1009, 876611608):  "00000001",   # CAN  BMS charging = 1
        (7, 1014, 1246777400): "429e0000",   # CANFD SOC 79.0f
        (5, 1014, 1246765118): "0000005a",   # CANFD range 90
        (7, 1005, 882901008):  "41680000",   # CANFD kwh 14.5f
        (5, 1009, 876609560):  "00000001",   # CANFD BMS charging = 1
    }
    word = table.get((tx, dev, fid))
    if word is None:
        print("Result: Parcel(\n  0x00000000: ffffffff 00000000 '........'\n)")
    else:
        print("Result: Parcel(\n  0x00000000: 00000000 " + word + " '....'\n)")
    sys.exit(0)
print("error: unknown command", file=sys.stderr)
sys.exit(1)
"#;

fn python() -> String {
    for cand in ["python", "python3", "py"] {
        if Command::new(cand).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return cand.to_string();
        }
    }
    panic!("no python found to run the fake adb script");
}

fn fake_shell(dir: &std::path::Path) -> Shell {
    let script: PathBuf = dir.join("fake_adb.py");
    std::fs::write(&script, FAKE_ADB).unwrap();
    Shell { runner: vec![python(), script.to_string_lossy().into_owned(), "shell".into()], timeout_ms: 4000 }
}

#[test]
fn adb_source_reads_can_table_end_to_end() {
    let dir = std::env::temp_dir().join("dlink_fake_adb_can");
    std::fs::create_dir_all(&dir).unwrap();
    let shell = fake_shell(&dir);

    assert_eq!(detect_protocol(&shell), Some(Protocol::Can));
    assert_eq!(shell.getprop("ro.product.model").as_deref(), Some("Song Pro"));

    let mut src = AdbSource::new(shell, None);
    assert_eq!(src.protocol, Protocol::Can);
    assert!(src.poll_once(), "poll_once should read at least one signal");
    let st = src.poll(0.0);
    assert_eq!(st.soc, 78.0);
    assert_eq!(st.range_km, 85.0);
    assert!(st.charging);
    assert!(!st.fuel_valid);
    assert!(!st.battery_kwh_valid);
    assert!(src.online());
    assert_eq!(src.source_name(), "ADB · CAN");
}

#[test]
fn adb_source_reads_canfd_table_end_to_end() {
    let dir = std::env::temp_dir().join("dlink_fake_adb_canfd");
    std::fs::create_dir_all(&dir).unwrap();
    let shell = fake_shell(&dir);

    let mut src = AdbSource::new(shell, Some(Protocol::CanFd));
    assert!(src.poll_once());
    let st = src.poll(0.0);
    assert_eq!(st.soc, 79.0);
    assert_eq!(st.range_km, 90.0);
    assert!((st.battery_kwh_remaining - 14.5).abs() < 1e-4);
    assert!(st.charging);
    assert!(st.battery_kwh_valid);
    assert_eq!(src.source_name(), "ADB · CANFD");
}

#[test]
fn missing_gadget_goes_offline() {
    let shell = Shell { runner: vec!["dlink-no-such-binary-xyz".into()], timeout_ms: 1000 };
    let mut src = AdbSource::new(shell, Some(Protocol::Can));
    assert!(!src.poll_once());
    let st = src.poll(0.0);
    assert!(!src.online());
    assert_ne!(st.soc, 0.0, "state keeps last known defaults when offline");
}

//! 应用内直连车机（设置页「应用内直连」→ 在 app 进程里执行 `service call autoservice`）的测试。
//! 用 python 假 `service` 脚本模拟车机回复，走真实的子进程 + Parcel 解析路径。

use dlink_desktop::app::{App, Opts, SourceKind};
use dlink_desktop::link;
use dlink_desktop::theme::ThemeMode;
use dlink_signals::byd::{Protocol, Shell};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};
use std::path::PathBuf;
use std::process::Command;

const FAKE_OK: &str = r#"
import sys
args = sys.argv[1:]
if args[:1] == ["getprop"]:
    print({"ro.car.protocol": "CAN"}.get(args[1], ""))
    sys.exit(0)
if args[:3] == ["service", "call", "autoservice"]:
    tx, dev, fid = int(args[3]), int(args[5]), int(args[7])
    table = {
        (7, 1014, 1033543720): "429c0000",   # CAN SOC 78.0f
        (5, 1014, 1033203771): "00000055",   # CAN range 85
        (5, 1009, 876611608):  "00000001",   # 充电中
    }
    word = table.get((tx, dev, fid))
    if word is None:
        print("Result: Parcel(\n  0x00000000: ffffffff 00000000 '........'\n)")
    else:
        print("Result: Parcel(\n  0x00000000: 00000000 " + word + " '....'\n)")
    sys.exit(0)
sys.exit(1)
"#;

const FAKE_DENIED: &str = r#"
import sys
print("java.lang.SecurityException: Permission Denial: read BYDAUTO_STATISTIC_GET", file=sys.stderr)
sys.exit(255)
"#;

fn python() -> String {
    for cand in ["python", "python3", "py"] {
        if Command::new(cand).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return cand.to_string();
        }
    }
    panic!("no python found");
}

fn fake_shell(tag: &str, script_body: &str) -> Shell {
    let dir: PathBuf = std::env::temp_dir().join(format!("dlink_fake_local_{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake_service.py");
    std::fs::write(&script, script_body).unwrap();
    Shell { runner: vec![python(), script.to_string_lossy().into_owned()], timeout_ms: 4000 }
}

fn mk_app() -> (egui::Context, App, f64) {
    let ctx = egui::Context::default();
    let opts = Opts {
        source: SourceKind::Mock,
        page: 3,
        theme: ThemeMode::Dark,
        clock: Some((21, 38)),
        shot: None,
        sim_seconds: 0.0,
        size: (1920.0, 1080.0),
        max_seconds: None,
        fullscreen: false,
    };
    (ctx.clone(), App::new_with_ctx(&ctx, opts), 0.0)
}

fn step(ctx: &egui::Context, app: &mut App, t: &mut f64, events: Vec<Event>) {
    *t += 1.0 / 60.0;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1080.0))),
        events,
        time: Some(*t),
        predicted_dt: 1.0 / 60.0,
        focused: true,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        ui.set_min_size(egui::vec2(1920.0, 1080.0));
        app.ui_impl(ui);
    });
    out.textures_delta.clear();
}

#[test]
fn probe_reads_soc_through_local_service_call() {
    let shell = fake_shell("ok", FAKE_OK);
    let r = link::probe_with(&shell);
    assert!(r.ok, "应探测成功: {r:?}");
    assert_eq!(r.soc, Some(78.0));
    assert_eq!(r.protocol, Some(Protocol::Can));
    assert!(r.msg.contains("直连成功") && r.msg.contains("78"), "msg={}", r.msg);
}

#[test]
fn probe_permission_denied_gives_actionable_message() {
    let shell = fake_shell("denied", FAKE_DENIED);
    let r = link::probe_with(&shell);
    assert!(!r.ok);
    assert_eq!(r.soc, None);
    assert!(r.msg.contains("dlink-bridge"), "失败文案要指路到车机桥: {}", r.msg);
}

#[test]
fn direct_connect_switches_to_on_device_source_when_probe_ok() {
    let (ctx, mut app, mut t) = mk_app();
    step(&ctx, &mut app, &mut t, vec![]);
    app.direct_connect_with(fake_shell("ok2", FAKE_OK));
    assert!(app.link.busy, "探测应在后台进行");
    for _ in 0..240 {
        step(&ctx, &mut app, &mut t, vec![]);
        if !app.link.busy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(!app.link.busy, "探测应结束");
    let (msg, ok) = app.link.result.clone().expect("应有结果");
    assert!(ok, "msg={msg}");
    assert!(msg.contains("78"), "探测结果应带 SOC 78: {msg}");
    assert!(app.source_label.contains("车机"), "数据源标签应变成车机: {}", app.source_label);
    assert!(app.read_only_source(), "切到车机数据源后应为只读源");
}

#[test]
fn direct_connect_without_service_binary_fails_gracefully() {
    let (ctx, mut app, mut t) = mk_app();
    step(&ctx, &mut app, &mut t, vec![]);
    // 本机（Windows PC）没有 `service` 命令：直接走 Shell::local()
    app.direct_connect();
    for _ in 0..240 {
        step(&ctx, &mut app, &mut t, vec![]);
        if !app.link.busy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let (msg, ok) = app.link.result.clone().expect("应有结果");
    assert!(!ok, "PC 上直连应失败并给结论: {msg}");
    assert!(msg.contains("service call") || msg.contains("直连"), "msg={msg}");
    assert!(app.source_label.starts_with("模拟"), "失败后不应切源: {}", app.source_label);
}

#[test]
fn settings_direct_button_triggers_probe() {
    let (ctx, mut app, mut t) = mk_app();
    for _ in 0..30 {
        step(&ctx, &mut app, &mut t, vec![]);
    }
    assert!(app.link.result.is_none());
    // 「应用内直连」按钮：数据源卡片 (400..578, 602..648) 中心 (489, 625)
    let p = Pos2::new(489.0, 625.0);
    step(&ctx, &mut app, &mut t, vec![Event::PointerMoved(p)]);
    step(&ctx, &mut app, &mut t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![]);
    assert!(app.link.busy || app.link.result.is_some(), "点按钮应触发直连探测");
    for _ in 0..240 {
        step(&ctx, &mut app, &mut t, vec![]);
        if !app.link.busy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let (msg, _ok) = app.link.result.clone().expect("应有结果");
    assert!(msg.contains("service call") || msg.contains("直连"), "msg={msg}");
}

#[test]
fn guide_button_opens_permission_guide_and_esc_closes() {
    let (ctx, mut app, mut t) = mk_app();
    for _ in 0..30 {
        step(&ctx, &mut app, &mut t, vec![]);
    }
    assert!(!app.link.guide_open);
    // 「权限引导」按钮：数据源卡片 (590..762, 602..648) 中心 (676, 625)
    let p = Pos2::new(676.0, 625.0);
    step(&ctx, &mut app, &mut t, vec![Event::PointerMoved(p)]);
    step(&ctx, &mut app, &mut t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![]);
    assert!(app.link.guide_open, "点权限引导应打开弹层");
    assert!(app.link.adb.is_some(), "打开弹层时应刷新一次系统开关状态");
    // 再跑几帧（渲染弹层，不应崩）
    for _ in 0..5 {
        step(&ctx, &mut app, &mut t, vec![]);
    }
    step(&ctx, &mut app, &mut t, vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
    step(&ctx, &mut app, &mut t, vec![]);
    assert!(!app.link.guide_open, "Esc 应关闭权限引导");
}

fn click_xy(ctx: &egui::Context, app: &mut App, t: &mut f64, x: f32, y: f32) {
    let p = Pos2::new(x, y);
    step(ctx, app, t, vec![Event::PointerMoved(p)]);
    step(ctx, app, t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    step(ctx, app, t, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    step(ctx, app, t, vec![]);
}

#[test]
fn default_home_buttons_clickable_and_pc_state_unknown() {
    let (ctx, mut app, mut t) = mk_app();
    for _ in 0..30 {
        step(&ctx, &mut app, &mut t, vec![]);
    }
    // PC 上读不到默认桌面状态
    assert_eq!(app.home_default, None);
    // 「设为默认桌面」(964..1174, 398..448) 中心 (1069, 423)
    click_xy(&ctx, &mut app, &mut t, 1069.0, 423.0);
    let toast = app.toast.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(!toast.is_empty(), "点设为默认桌面应有提示");
    // 「取消默认桌面」(1186..1396, 398..448) 中心 (1291, 423)
    app.toast = None;
    click_xy(&ctx, &mut app, &mut t, 1291.0, 423.0);
    let toast2 = app.toast.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(!toast2.is_empty(), "点取消默认桌面应有提示");
    assert_eq!(app.home_default, None);
    assert!(dlink_signals::byd::Protocol::Can.as_str() == "CAN");
}

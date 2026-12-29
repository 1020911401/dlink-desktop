//! 更新检查 + AI 指令助手的回归测试（纯函数解析 + headless 应用动作）。

use dlink_desktop::ai::{self, AiAction, AiConfig, AiPlan};
use dlink_desktop::app::{App, Opts, SourceKind};
use dlink_desktop::theme::ThemeMode;
use dlink_desktop::update::{self, Latest};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};

fn mk_app(page: usize) -> (egui::Context, App, f64) {
    let ctx = egui::Context::default();
    let opts = Opts {
        source: SourceKind::Mock,
        page,
        theme: ThemeMode::Dark,
        clock: Some((21, 38)),
        shot: None,
        sim_seconds: 0.0,
        size: (1920.0, 1080.0),
        max_seconds: None,
        fullscreen: false,
    };
    let app = App::new_with_ctx(&ctx, opts);
    (ctx, app, 0.0)
}

fn frame(ctx: &egui::Context, app: &mut App, t: &mut f64, events: Vec<Event>) {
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

fn click(ctx: &egui::Context, app: &mut App, t: &mut f64, x: f32, y: f32) {
    let p = Pos2::new(x, y);
    frame(ctx, app, t, vec![Event::PointerMoved(p)]);
    frame(
        ctx,
        app,
        t,
        vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
    );
    frame(
        ctx,
        app,
        t,
        vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
    );
    frame(ctx, app, t, vec![]);
}

// ---------------- 更新检查 ----------------

#[test]
fn version_compare_respects_semver_prefix() {
    assert!(update::is_newer("v0.2.0", "0.1.0"));
    assert!(update::is_newer("0.10.0", "0.9.9"));
    assert!(update::is_newer("1.0", "0.9.9"));
    assert!(!update::is_newer("v0.1.0", "0.1.0"));
    assert!(!update::is_newer("0.1.0", "0.1.0"));
    assert!(!update::is_newer("v0.0.9", "0.1.0"));
    assert!(!update::is_newer("", "0.1.0"));
}

#[test]
fn release_json_parsed_and_proxied() {
    let json = r#"{
      "tag_name":"v0.2.0","html_url":"https://github.com/1020911401/dlink-desktop/releases/tag/v0.2.0",
      "body":"修了点东西",
      "assets":[{"name":"notes.txt","browser_download_url":"https://github.com/x/notes.txt"},
                {"name":"dlink-desktop.apk","browser_download_url":"https://github.com/1020911401/dlink-desktop/releases/download/v0.2.0/dlink-desktop.apk"}]}"#;
    let l = update::parse_release(json).expect("应能解析");
    assert_eq!(l.tag, "v0.2.0");
    assert!(l.apk_url.ends_with("dlink-desktop.apk"));
    // GitHub 直链自动套 gh-proxy 镜像
    let url = update::download_url(&l);
    assert!(url.starts_with("https://gh-proxy.com/https://github.com/"), "url={url}");
    // 非 GitHub 域名不动
    let other = Latest { tag: "v1".into(), notes: String::new(), apk_url: "https://example.com/a.apk".into(), html_url: String::new() };
    assert_eq!(update::download_url(&other), "https://example.com/a.apk");
    // 缺 tag_name → 报错而不是崩
    assert!(update::parse_release("{}").is_err());
    assert!(update::parse_release("not json").is_err());
}

// ---------------- AI 解析 ----------------

#[test]
fn plan_parses_fenced_json_and_drops_unknown_actions() {
    let content = "```json\n{\"say\":\"好的\",\"actions\":[{\"action\":\"ac_temp\",\"passenger\":false,\"target\":24},{\"action\":\"nuke\"},{\"action\":\"fan\",\"level\":99}]}\n```";
    let p = ai::parse_plan(content).expect("应能解析");
    assert_eq!(p.say, "好的");
    assert_eq!(p.actions.len(), 2, "未知 action 应被丢弃: {:?}", p.actions);
    assert_eq!(p.actions[0], AiAction::AcTemp { passenger: false, target: 24.0 });
    assert_eq!(p.actions[1], AiAction::Fan(7), "风量应夹到 0..7");
    assert!(ai::parse_plan("我不知道").is_err());
    // 只有 say 没有 actions 也合法
    let p = ai::parse_plan(r#"{"say":"今天晴"}"#).unwrap();
    assert!(p.actions.is_empty());
}

#[test]
fn request_rejects_missing_key_without_network() {
    let cfg = AiConfig::default();
    assert!(!cfg.ready());
    let e = ai::request(&cfg, "我有点冷", "").unwrap_err();
    assert!(e.contains("API key"), "err={e}");
    assert_eq!(cfg.endpoint(), "https://api.deepseek.com/v1/chat/completions");
}

// ---------------- AI 动作落到车控 ----------------

#[test]
fn apply_plan_drives_mock_vehicle_and_ui() {
    let (ctx, mut app, mut t) = mk_app(0);
    frame(&ctx, &mut app, &mut t, vec![]);
    let before = app.v.ac.temp_driver;
    let plan = AiPlan {
        say: "调好了".into(),
        actions: vec![
            AiAction::AcOn(true),
            AiAction::AcTemp { passenger: false, target: 24.0 },
            AiAction::Fan(5),
            AiAction::SeatHeat { passenger: false, level: 2 },
            AiAction::Sunroof(40.0),
            AiAction::SocTarget(50.0),
            AiAction::Page(2),
            AiAction::Play(false),
        ],
    };
    let done = ai::apply(&mut app, &plan);
    assert!(app.v.ac.on, "空调应开");
    assert_eq!(app.v.ac.temp_driver, 24.0, "主驾温度应到 24（之前 {before}）");
    assert_eq!(app.v.ac.fan, 5);
    assert_eq!(app.v.ac.seat_heat_driver, 2);
    assert_eq!(app.v.sunroof, 40.0);
    assert_eq!(app.v.soc_hold_target, 50.0);
    assert_eq!(app.page, 2, "应切到应用页");
    assert!(!app.media.playing, "应暂停播放");
    assert!(done.iter().any(|d| d.contains("主驾 24")), "done={done:?}");
    assert!(done.iter().any(|d| d.contains("风量 5")), "done={done:?}");
    assert!(done.iter().any(|d| d.contains("切到应用")), "done={done:?}");
}

#[test]
fn ai_scene_action_matches_acpanel_scene() {
    let (ctx, mut app, mut t) = mk_app(0);
    frame(&ctx, &mut app, &mut t, vec![]);
    let plan = AiPlan { say: String::new(), actions: vec![AiAction::Scene("一键清凉".into())] };
    ai::apply(&mut app, &plan);
    assert!(app.v.ac.on);
    assert_eq!(app.v.ac.temp_driver, 22.0);
    assert_eq!(app.v.ac.fan, 5);
    // 未知场景只回报，不报错
    let plan = AiPlan { say: String::new(), actions: vec![AiAction::Scene("漂移模式".into())] };
    let done = ai::apply(&mut app, &plan);
    assert!(done[0].contains("未知场景"), "done={done:?}");
}

#[test]
fn ai_without_key_opens_config_and_sets_error() {
    let (ctx, mut app, mut t) = mk_app(3);
    for _ in 0..30 {
        frame(&ctx, &mut app, &mut t, vec![]);
    }
    app.ai.cfg.api_key.clear();
    app.ai_send("我有点冷");
    assert!(!app.ai.busy, "没 key 不应发起请求");
    assert!(app.ai.open, "应自动打开面板");
    assert!(app.ai.cfg_open, "应展开配置区");
    assert!(app.ai.err.as_deref().unwrap_or("").contains("API key"));
}

#[test]
fn settings_ai_button_opens_panel_and_esc_closes() {
    let (ctx, mut app, mut t) = mk_app(3);
    for _ in 0..30 {
        frame(&ctx, &mut app, &mut t, vec![]);
    }
    assert!(!app.ai.open);
    // 「AI 助手」按钮：设置页右下卡片 (1286..1454, 838..890)
    click(&ctx, &mut app, &mut t, 1370.0, 864.0);
    assert!(app.ai.open, "点 AI 助手按钮应打开面板");
    // Esc 关闭面板（且不退出程序）
    frame(
        &ctx,
        &mut app,
        &mut t,
        vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(
        &ctx,
        &mut app,
        &mut t,
        vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&ctx, &mut app, &mut t, vec![]);
    assert!(!app.ai.open, "Esc 应关闭 AI 面板");
}

/// 应用内更新的安装通道：给 bridge 发 `install <path>`，解析 `ok` / `err …`。
#[test]
fn bridge_install_sends_path_and_parses_ok_err() {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    let h = std::thread::spawn(move || {
        for reply in ["ok\n", "err INSTALL_FAILED_VERSION_DOWNGRADE\n"] {
            let (mut s, _) = l.accept().unwrap();
            let mut line = String::new();
            BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
            assert!(line.starts_with("install "), "bridge 应收到 install <path>，实际: {line:?}");
            s.write_all(reply.as_bytes()).unwrap();
        }
    });
    let r1 = dlink_desktop::update::bridge_install_at("/sdcard/Android/data/com.dlink.desktop/files/update.apk", &addr);
    assert_eq!(r1, Ok("ok".to_string()));
    let r2 = dlink_desktop::update::bridge_install_at("/x.apk", &addr);
    assert!(r2.is_err(), "err 应转成 Err");
    assert!(r2.unwrap_err().contains("VERSION_DOWNGRADE"));
    h.join().unwrap();
    // 连不上时要给明确错误（不是 panic）
    let bad = dlink_desktop::update::bridge_install_at("/x.apk", "127.0.0.1:1");
    assert!(bad.unwrap_err().contains("bridge"));
}

/// 资产选择：GitHub 返回的 assets 里 home 变体排前面时，仍应该选主包 `dlink-desktop.apk`。
#[test]
fn parse_release_prefers_primary_apk_over_home_variant() {
    let json = r#"{"tag_name":"v0.1.1","html_url":"https://x","body":"n","assets":[
        {"name":"dlink-desktop-home.apk","browser_download_url":"https://x/home.apk"},
        {"name":"dlink-desktop.apk","browser_download_url":"https://x/main.apk"},
        {"name":"notes.txt","browser_download_url":"https://x/notes.txt"}]}"#;
    let l = dlink_desktop::update::parse_release(json).expect("parse");
    assert_eq!(l.tag, "v0.1.1");
    assert_eq!(l.apk_url, "https://x/main.apk");
    // 没有主包名时回退第一个 .apk
    let json2 = r#"{"tag_name":"v0.1.2","assets":[{"name":"foo.apk","browser_download_url":"https://x/foo.apk"}]}"#;
    assert_eq!(dlink_desktop::update::parse_release(json2).unwrap().apk_url, "https://x/foo.apk");
}

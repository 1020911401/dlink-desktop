//! Headless 交互逻辑测试：用 `egui::Context::run` 直接驱动 `App::ui_impl`，
//! 模拟指针点击 / 键盘 / 滑动，检查状态变化（不需要窗口，也不需要 eframe）。

use dlink_desktop::app::{App, Opts, SourceKind};
use dlink_desktop::theme::ThemeMode;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

struct H10 {
    ctx: egui::Context,
    app: App,
    t: f64,
}

impl H10 {
    fn new(source: SourceKind, page: usize) -> Self {
        let ctx = egui::Context::default();
        let opts = Opts {
            source,
            page,
            theme: ThemeMode::Dark,
            clock: Some((21, 38)),
            shot: None,
            sim_seconds: 0.0,
            size: (W, H),
            max_seconds: None,
            fullscreen: false,
        };
        let app = App::new_with_ctx(&ctx, opts);
        let mut h = Self { ctx, app, t: 0.0 };
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.frame_after(1.0 / 60.0, events);
    }

    /// 让 0.28s 的切页滑入动画走完（之后控件回到最终坐标）
    fn settle(&mut self) {
        for _ in 0..26 {
            self.frame(vec![]);
        }
    }

    /// 时间前进 `gap` 秒后跑一帧（模拟休眠/后台回来后的大时间间隔）。
    fn frame_after(&mut self, gap: f64, events: Vec<Event>) {
        self.t += gap;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
            events,
            time: Some(self.t),
            predicted_dt: 1.0 / 60.0,
            focused: true,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| {
            ui.set_min_size(egui::vec2(W, H));
            app.ui_impl(ui);
        });
        // headless：没有 GPU 后端消费纹理增量，清掉避免 TexturesDelta 的 debug 断言
        out.textures_delta.clear();
    }

    fn press(&mut self, x: f32, y: f32) {
        let p = Pos2::new(x, y);
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn release(&mut self, x: f32, y: f32) {
        let p = Pos2::new(x, y);
        self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        self.frame(vec![]);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.press(x, y);
        self.release(x, y);
    }

    fn key(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.frame(vec![]);
    }

    fn swipe(&mut self, x0: f32, x1: f32) {
        let y = 500.0;
        self.press(x0, y);
        let steps = 6;
        for i in 1..=steps {
            let x = x0 + (x1 - x0) * i as f32 / steps as f32;
            self.frame(vec![Event::PointerMoved(Pos2::new(x, y))]);
        }
        self.release(x1, y);
    }
}

fn mock() -> SourceKind {
    SourceKind::Mock
}

#[test]
fn seat_heat_cycles_0_1_2_3_0() {
    let mut h = H10::new(mock(), 0);
    assert_eq!(h.app.v.ac.seat_heat_driver, 0);
    h.click(200.0, 1008.0); // 点主驾温度打开空调面板
    assert!(h.app.ac_panel, "点温度应打开空调面板");
    for expect in [1u8, 2, 3, 0] {
        h.click(258.0, 730.0); // 面板第 2 行「主驾座椅加热」
        assert_eq!(h.app.v.ac.seat_heat_driver, expect, "toast={:?}", h.app.toast);
    }
}

#[test]
fn fan_cycles_1_to_7_and_wraps() {
    let mut h = H10::new(mock(), 0);
    assert_eq!(h.app.v.ac.fan, 3);
    h.click(200.0, 1008.0); // 打开空调面板
    for expect in [4u8, 5, 6, 7, 1] {
        h.click(1272.0, 630.0); // 面板第 1 行「风量 +」
        assert_eq!(h.app.v.ac.fan, expect, "toast={:?}", h.app.toast);
    }
}

#[test]
fn temp_buttons_step_half_degree() {
    let mut h = H10::new(mock(), 0);
    let t0 = h.app.v.ac.temp_driver;
    h.click(200.0 + 80.0 + 24.0, 1004.0); // 主驾 +
    assert!((h.app.v.ac.temp_driver - (t0 + 0.5)).abs() < 1e-4);
    h.click(200.0 - 128.0 + 24.0, 1004.0); // 主驾 -
    h.click(200.0 - 128.0 + 24.0, 1004.0);
    assert!((h.app.v.ac.temp_driver - (t0 - 0.5)).abs() < 1e-4);
    // 副驾
    let p0 = h.app.v.ac.temp_passenger;
    h.click(1728.0 + 80.0 + 24.0, 1004.0);
    assert!((h.app.v.ac.temp_passenger - (p0 + 0.5)).abs() < 1e-4);
}

#[test]
fn dock_navigation_and_home() {
    let mut h = H10::new(mock(), 0);
    h.click(722.0, 998.0); // 车辆
    assert_eq!(h.app.page, 1);
    h.click(1198.0, 998.0); // 应用
    assert_eq!(h.app.page, 2);
    h.click(960.0, 996.0); // Home
    assert_eq!(h.app.page, 0);
    h.click(842.0, 998.0); // 导航（回首页 + 启动默认地图）
    assert_eq!(h.app.page, 0);
    assert!(h.app.toast.as_ref().map(|(t, _)| t.contains("高德")).unwrap_or(false));
}

#[test]
fn swipe_left_right_switches_pages() {
    let mut h = H10::new(mock(), 0);
    h.swipe(1100.0, 600.0);
    assert_eq!(h.app.page, 1, "左滑→车辆页");
    h.swipe(1100.0, 600.0);
    assert_eq!(h.app.page, 2, "左滑→应用页");
    h.swipe(1100.0, 600.0);
    assert_eq!(h.app.page, 3, "左滑→设置页");
    h.swipe(1100.0, 600.0);
    assert_eq!(h.app.page, 3, "已是最后一页不再前进");
    h.swipe(600.0, 1100.0);
    assert_eq!(h.app.page, 2, "右滑→回应用页");
    h.swipe(600.0, 1100.0);
    assert_eq!(h.app.page, 1, "右滑→回车辆页");
}

#[test]
fn media_seek_bar_sets_position() {
    let mut h = H10::new(mock(), 0);
    h.app.media.playing = false;
    h.app.media.pos = 0.0;
    h.frame(vec![]);
    h.click(1556.0 + 296.0 * 0.5, 320.0); // 音乐卡进度条中点
    let expect = h.app.media.dur * 0.5;
    assert!(
        (h.app.media.pos - expect).abs() < 3.0,
        "pos={} expect~{}",
        h.app.media.pos,
        expect
    );
}

#[test]
fn app_tile_click_toasts_app_name() {
    let mut h = H10::new(mock(), 2);
    h.click(234.0, 255.0); // 应用页第一个（高德地图）→ 现在会启动默认地图，PC 上是演示提示
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("高德"), "toast={t}");
}

#[test]
fn read_only_source_blocks_controls_and_key_shortcuts() {
    // 离线 bridge：只读（无控制）
    let mut h = H10::new(SourceKind::Bridge { addr: Some("127.0.0.1:1".into()) }, 0);
    assert!(h.app.read_only_source());
    h.click(200.0, 1008.0); // 打开空调面板（只读下也能看面板）
    h.click(258.0, 730.0); // 主驾座椅加热 → 应被拦截
    assert_eq!(h.app.v.ac.seat_heat_driver, 0);
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("只读"), "toast={t}");
    // C 键（插枪）在只读下不能假装成功
    h.key(Key::C);
    assert!(!h.app.v.charging);
    let t2 = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t2.contains("只读"), "toast={t2}");
}

#[test]
fn hot_scene_applies_ac_changes() {
    let mut h = H10::new(mock(), 0);
    // 快捷场景在空调面板第 3 行：4 个 tile 各 346×76，y 800..876，点后自动收起面板
    h.click(200.0, 1008.0);
    h.click(405.0, 838.0); // 一键清凉
    assert!((h.app.v.ac.temp_driver - 22.0).abs() < 1e-4);
    assert!((h.app.v.ac.temp_passenger - 22.0).abs() < 1e-4);
    assert_eq!(h.app.v.ac.fan, 5);
    assert!(h.app.v.ac.on);
    assert!(!h.app.ac_panel, "点场景后应收起面板");
    // 一键温暖
    h.click(200.0, 1008.0);
    h.click(767.0, 838.0);
    assert!((h.app.v.ac.temp_driver - 26.0).abs() < 1e-4);
    assert_eq!(h.app.v.ac.seat_heat_driver, 2);
    // 洗车模式 → 关空调 + 关内循环
    h.click(200.0, 1008.0);
    h.click(1491.0, 838.0);
    assert!(!h.app.v.ac.on);
    assert!(!h.app.v.ac.recirc);
}

#[test]
fn keyboard_shortcuts() {
    let mut h = H10::new(mock(), 0);
    h.key(Key::C);
    assert!(h.app.v.charging);
    h.key(Key::D);
    assert!(h.app.v.doors.fl);
    h.key(Key::F);
    assert!(h.app.v.ac.defrost);
    h.key(Key::Num3);
    assert_eq!(h.app.page, 2);
    h.key(Key::Num1);
    assert_eq!(h.app.page, 0);
    let playing = h.app.media.playing;
    h.key(Key::Space);
    assert_ne!(h.app.media.playing, playing);
}

#[test]
fn theme_segment_button_switches_theme() {
    let mut h = H10::new(mock(), 3); // 主题切换在独立的「设置」页
    assert!(h.app.pal.dark);
    // 浅色按钮：x 334..584, y 258..320
    h.click(459.0, 289.0);
    assert_eq!(h.app.theme_mode, ThemeMode::Light);
    h.frame(vec![]);
    assert!(!h.app.pal.dark, "切到浅色后调色板应在下一帧变浅");
}

#[test]
fn s_key_requests_screenshot_without_exiting() {
    let mut h = H10::new(mock(), 0);
    h.key(Key::S);
    h.frame(vec![]);
    let shot = h.app.shot.as_ref().expect("S 键应发起截图");
    assert!(!shot.exit_after, "交互式截图保存后应继续运行，不能退出");
    assert!(shot.path.ends_with(".png"), "path={}", shot.path);
    // 截图进行中再按 S 不重复发起
    h.key(Key::S);
    assert!(h.app.shot.is_some());
}

#[test]
fn t_key_cycles_theme_with_toast() {
    let mut h = H10::new(mock(), 0);
    assert_eq!(h.app.theme_mode, ThemeMode::Dark);
    h.key(Key::T);
    assert_eq!(h.app.theme_mode, ThemeMode::Light);
    assert!(h.app.toast.as_ref().map(|(t, _)| t.contains("浅色")).unwrap_or(false));
    h.key(Key::T);
    assert_eq!(h.app.theme_mode, ThemeMode::Auto);
    h.key(Key::T);
    assert_eq!(h.app.theme_mode, ThemeMode::Dark);
}

#[test]
fn long_sleep_wake_resets_transient_state_and_does_not_jump() {
    let mut h = H10::new(mock(), 0);
    // 造出一些「睡前」的瞬时状态
    h.app.toast = Some(("陈旧提示".into(), 0.0));
    h.app.media.playing = true;
    h.app.media.pos = 10.0;
    let pos0 = h.app.media.pos;
    // 息屏/后台 10 分钟后回来
    h.frame_after(600.0, vec![]);
    assert!(h.app.toast.is_none(), "唤醒后旧 toast 应被清掉");
    let dpos = h.app.media.pos - pos0;
    assert!(dpos <= 2.5, "媒体进度不能按休眠时长跳变: +{dpos}");
    assert!(h.app.media.pos.is_finite() && h.app.disp_speed.is_finite());
    // 唤醒后继续正常出帧（活跃窗口内不会崩、页面还在）
    h.frame(vec![]);
    h.frame_after(0.016, vec![]);
    assert_eq!(h.app.page, 0);
    // 普通小间隔帧不会误判为唤醒：toast 应保留
    h.app.toast = Some(("正常提示".into(), 0.0));
    h.frame(vec![]);
    assert!(h.app.toast.is_some());
}

#[test]
fn clock_follows_wall_time_not_clamped_dt() {
    let mut h = H10::new(mock(), 0); // --at 21:38:secs
    let before = h.app.now_hms;
    h.frame_after(10.0, vec![]);
    let after = h.app.now_hms;
    // --at 假时钟的秒数由 t 推进；休眠大间隔被 clamp 到 3s，秒针不应冻结
    let adv = (after.2 + 60 - before.2) % 60;
    assert!((2..=59).contains(&adv), "秒针应前进，实际 {adv} ({before:?} -> {after:?})");
}

#[test]
fn ac_panel_opens_by_temperature_toggles_and_closes_by_scrim_or_esc() {
    let mut h = H10::new(mock(), 0);
    assert!(!h.app.ac_panel);
    h.click(200.0, 1008.0); // 主驾温度
    assert!(h.app.ac_panel);
    h.click(200.0, 1008.0); // 再点一次关闭
    assert!(!h.app.ac_panel);
    h.click(1728.0, 1008.0); // 副驾温度也能开
    assert!(h.app.ac_panel);
    h.click(700.0, 300.0); // 点幕布（面板外）关闭
    assert!(!h.app.ac_panel);
    h.click(200.0, 1008.0);
    h.key(Key::Escape); // Esc 先关面板（不退出）
    assert!(!h.app.ac_panel);
    // 面板打开时左右滑动不切页
    h.click(200.0, 1008.0);
    h.swipe(1100.0, 600.0);
    assert_eq!(h.app.page, 0);
}

#[test]
fn rail_switches_pages() {
    let mut h = H10::new(mock(), 0);
    h.click(70.0, 560.0); // 竖排快捷栏「车辆」
    assert_eq!(h.app.page, 1);
    h.click(960.0, 996.0); // Dock Home 回首页
    assert_eq!(h.app.page, 0);
    h.settle(); // 等切页滑入结束（滑入中页面坐标有偏移）
    h.click(70.0, 688.0); // 快捷栏「应用」
    assert_eq!(h.app.page, 2);
    h.click(960.0, 996.0);
    h.settle();
    h.click(70.0, 176.0); // 快捷栏「导航」→ 留在首页并启动默认地图
    assert_eq!(h.app.page, 0);
    assert!(h.app.toast.as_ref().map(|(t, _)| t.contains("高德")).unwrap_or(false));
    h.settle();
    h.click(70.0, 816.0); // 快捷栏「设置」→ 独立设置页 page 3
    assert_eq!(h.app.page, 3);
}

#[test]
fn apps_page_has_settings_button_and_moved_grid() {
    let mut h = H10::new(mock(), 2);
    // 4×3 网格：第 12 个磁贴（相册）在右下，点它保持原来的「正在打开」提示
    h.click(1620.0, 812.0);
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("正在打开 相册"), "toast={t}");
    // 应用页右上「设置」按钮 → page 3
    h.click(1620.0, 111.0);
    assert_eq!(h.app.page, 3);
}

#[test]
fn default_map_and_music_cycle_and_persist_in_prefs() {
    let mut h = H10::new(mock(), 3); // 设置页
    assert_eq!(h.app.prefs.map_idx, 0);
    h.click(1412.0, 272.0); // 点「默认地图」行 → 切到下一个候选
    assert_eq!(h.app.prefs.map_idx, 1);
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("默认地图") && t.contains("高德地图"), "toast={t}");
    h.click(1412.0, 334.0); // 「默认音乐」行
    assert_eq!(h.app.prefs.music_idx, 1);
    assert_eq!(h.app.map_choice().0, "高德地图");
    // 候选顺序：酷我音乐车机版 → 汽水音乐 → QQ音乐 → 网易云音乐 → 酷狗音乐
    assert_eq!(h.app.music_choice().0, "汽水音乐");
}

fn touch_event(id: u64, phase: egui::TouchPhase, x: f32, y: f32) -> Event {
    Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(id),
        phase,
        pos: Pos2::new(x, y),
        force: None,
    }
}

#[test]
fn three_finger_gesture_changes_temp_and_fan_without_switching_page() {
    let mut h = H10::new(mock(), 0);
    let t0 = h.app.v.ac.temp_driver; // 22.0
    let f0 = h.app.v.ac.fan; // 3
    // ---- 三指上滑 120 点 → 主驾温度 +0.5 ----
    for i in 0..3u64 {
        h.frame(vec![touch_event(i, egui::TouchPhase::Start, 500.0 + i as f32 * 150.0, 700.0)]);
    }
    for step in 1..=4 {
        let dy = -30.0 * step as f32;
        let mut ev = Vec::new();
        for i in 0..3u64 {
            ev.push(touch_event(i, egui::TouchPhase::Move, 500.0 + i as f32 * 150.0, 700.0 + dy));
        }
        h.frame(ev);
    }
    let mut ev = Vec::new();
    for i in 0..3u64 {
        ev.push(touch_event(i, egui::TouchPhase::End, 500.0 + i as f32 * 150.0, 580.0));
    }
    h.frame(ev);
    h.frame(vec![]);
    assert_eq!(h.app.v.ac.temp_driver, t0 + 0.5, "三指上滑应升温 0.5°C (toast={:?})", h.app.toast);
    // ---- 三指右滑 120 点 → 风量 +1 ----
    for i in 0..3u64 {
        h.frame(vec![touch_event(i, egui::TouchPhase::Start, 400.0 + i as f32 * 150.0, 500.0)]);
    }
    for step in 1..=4 {
        let dx = 30.0 * step as f32;
        let mut ev = Vec::new();
        for i in 0..3u64 {
            ev.push(touch_event(i, egui::TouchPhase::Move, 400.0 + i as f32 * 150.0 + dx, 500.0));
        }
        h.frame(ev);
    }
    let mut ev = Vec::new();
    for i in 0..3u64 {
        ev.push(touch_event(i, egui::TouchPhase::End, 400.0 + i as f32 * 150.0 + 120.0, 500.0));
    }
    h.frame(ev);
    h.frame(vec![]);
    assert_eq!(h.app.v.ac.fan, f0 + 1, "三指右滑应 +1 档风量");
    assert_eq!(h.app.page, 0, "三指横滑不应触发单指切页");
}

#[test]
fn soc_hold_settings_card_works() {
    let mut h = H10::new(mock(), 3); // 设置页
    assert!(!h.app.v.soc_hold_forced);
    assert_eq!(h.app.v.soc_hold_target, 25.0);
    // 切「强制保电」
    h.click(391.0, 824.0);
    assert!(h.app.v.soc_hold_forced, "点强制保电应切换");
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("强制保电"), "toast={t}");
    // 目标 SOC 25 → 30 → 35（+），再 − 回 30
    h.click(816.0, 800.0);
    assert_eq!(h.app.v.soc_hold_target, 30.0);
    h.click(816.0, 800.0);
    assert_eq!(h.app.v.soc_hold_target, 35.0);
    h.click(586.0, 800.0);
    assert_eq!(h.app.v.soc_hold_target, 30.0);
    // 回到「智能保电」
    h.click(171.0, 824.0);
    assert!(!h.app.v.soc_hold_forced);
}

#[test]
fn sunroof_sunshade_and_trunk_quick_controls_with_confirm() {
    // 车辆页（page 1）「车身与车窗」2×6 网格：cell 155×60 @ (872,756) gap 8/10
    let mut h = H10::new(mock(), 1);
    // ---- 天窗：0 → 20 → 40 → 60 → 80 → 100 → 0 ----
    assert_eq!(h.app.v.sunroof, 0.0);
    for expect in [20.0f32, 40.0, 60.0, 80.0, 100.0, 0.0] {
        h.click(933.0, 856.0); // 天窗（row2 col0）
        assert_eq!(h.app.v.sunroof, expect, "toast={:?}", h.app.toast);
    }
    // ---- 遮阳帘 ----
    h.click(1100.0, 856.0); // row2 col1
    assert_eq!(h.app.v.sunshade, 20.0);
    // ---- 后备箱：开 → 先弹二次确认；取消不生效 ----
    assert!(!h.app.v.doors.trunk);
    h.click(1601.0, 786.0); // 后备箱（row1 col4）
    assert!(h.app.trunk_confirm.is_some(), "打开后备箱应弹二次确认");
    assert!(!h.app.v.doors.trunk);
    h.click(740.0, 600.0 + 2.0); // 取消按钮中心约 (750, 602)
    assert!(h.app.trunk_confirm.is_none());
    assert!(!h.app.v.doors.trunk);
    // 再点 → 确认开启
    h.click(1601.0, 786.0);
    assert!(h.app.trunk_confirm.is_some());
    h.click(1170.0, 602.0); // 确认开启
    assert!(h.app.v.doors.trunk, "确认后后备箱应打开");
    assert!(h.app.trunk_confirm.is_none());
    // 已打开时再点 → 直接关闭，不再确认
    h.click(1601.0, 786.0);
    assert!(h.app.trunk_confirm.is_none());
    assert!(!h.app.v.doors.trunk);
}

#[test]
fn home_car_wallpaper_toggle_and_quick_buttons() {
    let mut h = H10::new(mock(), 0);
    assert!(!h.app.home_car, "默认是地图壁纸");
    // 右上切换按钮（地图→车模壁纸）
    h.click(1116.0, 207.0);
    assert!(h.app.home_car);
    // 车模壁纸上的快捷按钮：天窗 / 遮阳帘 / 后备箱
    h.click(1005.0, 554.0); // 天窗（按钮 816..1194, 526..582）
    assert_eq!(h.app.v.sunroof, 20.0);
    h.click(1005.0, 620.0); // 遮阳帘（592..648）
    assert_eq!(h.app.v.sunshade, 20.0);
    h.click(1005.0, 686.0); // 后备箱（658..714）→ 弹二次确认
    assert!(h.app.trunk_confirm.is_some());
    h.click(740.0, 602.0); // 取消
    assert!(h.app.trunk_confirm.is_none());
    assert!(!h.app.v.doors.trunk);
    h.click(1005.0, 686.0);
    h.click(1170.0, 602.0); // 确认开启
    assert!(h.app.v.doors.trunk);
    // 切回地图壁纸
    h.click(1116.0, 207.0);
    assert!(!h.app.home_car);
}

#[test]
fn accent_presets_and_custom_dialog_and_active_states() {
    let mut h = H10::new(mock(), 3); // 设置页
    assert_eq!(h.app.accent, eframe::egui::Color32::from_rgb(0x0A, 0x84, 0xFF));
    // 预设「绿」(index 1, cx=146, cy=424)
    h.click(146.0, 424.0);
    assert_eq!(h.app.accent, eframe::egui::Color32::from_rgb(0x30, 0xD1, 0x58));
    h.frame(vec![]);
    assert_eq!(h.app.pal.accent, h.app.accent, "调色板 accent 应跟随强调色");
    assert_eq!(h.app.pal.accent2, dlink_desktop::theme::mix(h.app.accent, eframe::egui::Color32::WHITE, 0.36));
    let t = h.app.toast.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert!(t.contains("强调色") && t.contains("绿"), "toast={t}");
    // 自定义按钮 (cx=436, cy=424) → 打开弹层
    h.click(436.0, 424.0);
    assert!(h.app.accent_dialog);
    // 点弹层里 鲜艳 行 第 3 个色相（hue 90°）→ 实时生效
    h.click(768.0, 424.0);
    let expect = dlink_desktop::theme::hsv(90.0, 0.88, 1.0);
    assert_eq!(h.app.accent, expect, "自定义色相应生效");
    h.frame(vec![]);
    assert_eq!(h.app.pal.accent, expect);
    // 完成 → 关闭
    h.click(1370.0, 716.0);
    assert!(!h.app.accent_dialog);
    // Esc 也能关
    h.click(436.0, 424.0);
    assert!(h.app.accent_dialog);
    h.key(Key::Escape);
    assert!(!h.app.accent_dialog);
}

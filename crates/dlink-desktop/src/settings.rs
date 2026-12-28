//! 设置页（独立页面，page 3）：外观（主题 + 强调色）/ 数据源 / 保电设置 / 默认应用 / 近 7 天能耗。

use crate::app::App;
use crate::theme::{self, dr, hit, mix, rgb, with_alpha, Cv, Icon};
use crate::theme::ThemeMode;
use eframe::egui::{self, Align2, Color32};

/// 强调色预设（按钮 / 激活页 / 进度条 / 环境光 一并生效）
pub const ACCENT_PRESETS: [(&str, u32); 6] = [
    ("蓝", 0x0A84FF),
    ("绿", 0x30D158),
    ("橙", 0xFF9F0A),
    ("紫", 0xBF5AF2),
    ("粉", 0xFF375F),
    ("黄", 0xFFD60A),
];

fn accent_rgb(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

pub fn draw(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;

    // ---- 页头 ----
    cv.text(44.0, 106.0, Align2::LEFT_CENTER, "设置", 34.0, true, pal.text);
    cv.text(44.0, 142.0, Align2::LEFT_CENTER, "外观 · 强调色 · 数据源 · 保电 · 默认应用 · 能耗", 15.0, false, pal.text3);
    let br = dr(1718.0, 88.0, 162.0, 46.0);
    let bresp = hit(ui, cv, br, "st_back");
    cv.fill(br, 23.0, if bresp.hovered() { pal.card_hi } else { pal.chip_bg() });
    cv.icon(Icon::ChevronLeft, br.min.x + 26.0, 111.0, 16.0, pal.text2, 1.0);
    cv.text(br.min.x + 44.0, 111.0, Align2::LEFT_CENTER, "返回桌面", 16.0, false, pal.text);
    if bresp.clicked() {
        app.set_page(0);
    }

    // ================= 外观（主题 + 强调色） =================
    let c1 = dr(40.0, 170.0, 880.0, 310.0);
    cv.card(c1, 32.0);
    cv.text(68.0, 204.0, Align2::LEFT_CENTER, "外观", 22.0, true, pal.text);
    cv.text(68.0, 244.0, Align2::LEFT_CENTER, "主题", 15.0, false, pal.text2);
    let opts: [(ThemeMode, &str); 3] = [(ThemeMode::Dark, "深色"), (ThemeMode::Light, "浅色"), (ThemeMode::Auto, "自动")];
    let bw = 250.0;
    for (i, (mode, label)) in opts.iter().enumerate() {
        let r = dr(68.0 + i as f32 * (bw + 16.0), 258.0, bw, 62.0);
        let resp = hit(ui, cv, r, ("set_theme", i));
        let sel = app.theme_mode == *mode;
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        if sel {
            cv.fill(r, 31.0, pal.accent);
            cv.stroke(r, 31.0, with_alpha(Color32::WHITE, 0.35), 1.0);
        } else {
            cv.fill(r, 31.0, mix(pal.tile, pal.card_hi, hn));
            cv.stroke(r, 31.0, with_alpha(Color32::WHITE, if pal.dark { 0.14 } else { 0.55 }), 1.0);
        }
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, *label, 20.0, sel, if sel { Color32::WHITE } else { pal.text });
        if resp.clicked() {
            app.set_theme(*mode);
        }
    }
    cv.text(68.0, 344.0, Align2::LEFT_CENTER, "自动：18:00–06:00 深色，其余时间浅色（按 T 键也能循环切换）", 14.0, false, pal.text3);

    // 强调色（按钮 / 激活页 / 进度条 / 环境光）
    cv.text(68.0, 384.0, Align2::LEFT_CENTER, "强调色", 15.0, false, pal.text2);
    let cur_accent = accent_rgb(app.accent);
    for (i, (_name, hex)) in ACCENT_PRESETS.iter().enumerate() {
        let cx = 88.0 + i as f32 * 58.0;
        let cy = 424.0;
        let r = dr(cx - 22.0, cy - 22.0, 44.0, 44.0);
        let resp = hit(ui, cv, r, ("accent_sw", i));
        let col = rgb(*hex);
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        let sel = cur_accent == *hex;
        if sel || hn > 0.01 {
            cv.glow(cx, cy, 34.0 + 8.0 * hn, with_alpha(col, 0.28 + 0.20 * hn));
        }
        cv.circle(cx, cy, 20.0, col);
        if sel {
            cv.circle_stroke(cx, cy, 23.5, 2.0, Color32::WHITE);
        } else {
            cv.circle_stroke(cx, cy, 20.0, 1.5, with_alpha(Color32::WHITE, 0.25 + 0.3 * hn));
        }
        if resp.clicked() {
            app.accent = col;
            app.save_accent();
            app.toast(format!("强调色：{}", _name));
        }
    }
    // 自定义按钮（彩色圆环 + `+`）
    {
        let cx = 88.0 + 6.0 * 58.0;
        let cy = 424.0;
        let r = dr(cx - 22.0, cy - 22.0, 44.0, 44.0);
        let resp = hit(ui, cv, r, "accent_custom");
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        // 12 段色环
        for k in 0..12 {
            let a0 = k as f32 / 12.0 * std::f32::consts::TAU - 0.22;
            let a1 = a0 + std::f32::consts::TAU / 12.0 * 0.82;
            cv.arc(cx, cy, 20.0, a0, a1, 5.0, theme::hsv(k as f32 * 30.0, 0.85, 1.0));
        }
        cv.circle(cx, cy, 15.0, mix(pal.tile, pal.card_hi, hn));
        cv.icon(Icon::Plus, cx, cy, 15.0, mix(pal.text2, pal.text, hn), 1.0);
        cv.text(cx + 32.0, cy, Align2::LEFT_CENTER, "自定义", 14.0, false, mix(pal.text2, pal.text, hn));
        if resp.clicked() {
            app.accent_dialog = true;
        }
    }
    cv.text(68.0, 462.0, Align2::LEFT_CENTER, "强调色用于按钮、激活页、进度条、环境光；自定义可调色相 + 鲜艳/柔和两档", 13.0, false, pal.text3);

    // ================= 数据源 =================
    let c2 = dr(40.0, 500.0, 880.0, 194.0);
    cv.card(c2, 32.0);
    cv.text(68.0, 534.0, Align2::LEFT_CENTER, "数据源", 22.0, true, pal.text);
    cv.circle(78.0, 576.0, 6.0, if app.src.online() { pal.good } else { pal.bad });
    cv.text(94.0, 576.0, Align2::LEFT_CENTER, &app.source_label, 20.0, true, pal.text);
    let is_mock = app.source_label.starts_with("模拟");
    let state = if is_mock {
        "模拟中"
    } else if app.src.online() {
        "在线"
    } else {
        "离线"
    };
    cv.text(892.0, 576.0, Align2::RIGHT_CENTER, state, 15.0, true, if app.src.online() { pal.good } else { pal.bad });
    for (i, (label, active)) in [("演示模拟", is_mock), ("车机信号", !is_mock)].iter().enumerate() {
        let r = dr(68.0 + i as f32 * 166.0, 602.0, 150.0, 46.0);
        let resp = hit(ui, cv, r, ("src_btn", i));
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        if *active {
            cv.fill(r, 23.0, pal.accent);
            cv.stroke(r, 23.0, with_alpha(Color32::WHITE, 0.35), 1.0);
        } else {
            cv.fill(r, 23.0, mix(pal.chip_bg(), pal.card_hi, hn));
        }
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, label, 16.0, *active, if *active { Color32::WHITE } else { pal.text2 });
        if resp.clicked() && !*active {
            if i == 0 {
                app.set_mock_source();
            } else {
                app.set_live_source();
            }
        }
    }
    // 应用内直连：app 进程里直接跑 service call autoservice（不经 bridge/adb）
    {
        let r = dr(400.0, 602.0, 178.0, 46.0);
        let resp = hit(ui, cv, r, "src_direct");
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        let busy = app.link.busy;
        cv.fill(r, 23.0, if busy { pal.chip_bg() } else { mix(pal.tile, pal.card_hi, hn + 0.25) });
        cv.stroke(r, 23.0, with_alpha(pal.accent, 0.45 + 0.3 * hn), 1.0);
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, if busy { "直连中…" } else { "应用内直连" }, 16.0, false, pal.text);
        if resp.clicked() && !busy {
            app.direct_connect();
        }
    }
    // 权限引导：接线步骤 + 直达开发者选项（app 不能给自己授 BYDAUTO 签名权限）
    {
        let r = dr(590.0, 602.0, 172.0, 46.0);
        let resp = hit(ui, cv, r, "src_guide");
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        cv.fill(r, 23.0, mix(pal.chip_bg(), pal.card_hi, hn));
        cv.stroke(r, 23.0, pal.card_stroke, 1.0);
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, "权限引导", 16.0, false, pal.text);
        if resp.clicked() {
            app.open_guide();
        }
    }
    // 动画帧率上限：30 ↔ 60 切换（写 dlink.conf 的 anim_fps=，空闲仍是 1Hz）
    {
        let r = dr(766.0, 602.0, 126.0, 46.0);
        let resp = hit(ui, cv, r, "src_fps");
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        cv.fill(r, 23.0, mix(pal.chip_bg(), pal.card_hi, hn));
        cv.stroke(r, 23.0, with_alpha(pal.accent, 0.5), 1.0);
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, &format!("帧率 {}", app.prefs.anim_fps), 16.0, false, pal.text);
        if resp.clicked() {
            app.toggle_anim_fps();
            let f = app.prefs.anim_fps;
            app.toast(format!("动画帧率上限：{f} fps（空闲仍 1Hz）"));
        }
    }
    // 帧率实测：10 秒自动翻页，结束打 `[bench]` 日志 + toast（车机上用 logcat 取）
    {
        let r = dr(756.0, 649.0, 136.0, 40.0);
        let resp = hit(ui, cv, r, "src_bench");
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        let running = app.bench.is_some();
        cv.fill(r, 20.0, if running { pal.accent } else { mix(pal.chip_bg(), pal.card_hi, hn) });
        cv.stroke(r, 20.0, if running { with_alpha(Color32::WHITE, 0.35) } else { pal.card_stroke }, 1.0);
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, if running { "测帧率中…" } else { "测帧率 10s" }, 14.5, false, if running { Color32::WHITE } else { pal.text2 });
        if resp.clicked() && !running {
            app.start_bench();
        }
    }
    let note = if app.read_only_source() && !app.src.online() {
        "未连上车机信号：车机 adb shell 里启动 dlink-bridge（127.0.0.1:45678），再点「车机信号」重连"
    } else if app.read_only_source() {
        "车机端读取 service call autoservice（只读）；车控需 shell / 系统签名"
    } else {
        "本地模拟：行驶循环 / 充电 / 空调 / 车门均可用鼠标与键盘操作"
    };
    if let Some((msg, ok)) = &app.link.result {
        cv.text_fit(68.0, 670.0, Align2::LEFT_CENTER, msg, 13.5, false, if *ok { pal.text2 } else { pal.warn }, 676.0);
    } else {
        cv.text_fit(68.0, 670.0, Align2::LEFT_CENTER, note, 13.5, false, pal.text3, 676.0);
    }

    // ================= 保电设置（DM-i 能量管理） =================
    let c5 = dr(40.0, 714.0, 880.0, 216.0);
    cv.card(c5, 32.0);
    let soc_now = app.v.soc;
    let forced_now = app.v.soc_hold_forced;
    let target_now = app.v.soc_hold_target;
    cv.text(68.0, 748.0, Align2::LEFT_CENTER, "保电设置", 22.0, true, pal.text);
    let cur = format!("当前电量 {:.0}%", soc_now);
    cv.text(892.0, 748.0, Align2::RIGHT_CENTER, &cur, 15.0, false, pal.text3);

    cv.text(68.0, 784.0, Align2::LEFT_CENTER, "保电模式", 14.0, false, pal.text2);
    for (i, (label, forced)) in [("智能保电", false), ("强制保电", true)].iter().enumerate() {
        let r = dr(68.0 + i as f32 * 220.0, 798.0, 206.0, 52.0);
        let resp = hit(ui, cv, r, ("soc_mode", i));
        let sel = forced_now == *forced;
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        if sel {
            cv.fill(r, 26.0, pal.accent);
            cv.stroke(r, 26.0, with_alpha(Color32::WHITE, 0.35), 1.0);
        } else {
            cv.fill(r, 26.0, mix(pal.tile, pal.card_hi, hn));
            cv.stroke(r, 26.0, with_alpha(Color32::WHITE, if pal.dark { 0.14 } else { 0.55 }), 1.0);
        }
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, *label, 18.0, sel, if sel { Color32::WHITE } else { pal.text });
        if resp.clicked() && !sel {
            app.cmd(dlink_signals::ControlCommand::ToggleSocForced);
            let f = app.v.soc_hold_forced;
            app.toast(if f { "保电模式：强制保电" } else { "保电模式：智能保电" });
        }
    }

    cv.text(560.0, 748.0, Align2::LEFT_CENTER, "电量保持目标 SOC", 14.0, false, pal.text2);
    let minus = dr(560.0, 774.0, 52.0, 52.0);
    let plus = dr(790.0, 774.0, 52.0, 52.0);
    if theme::icon_button(ui, cv, minus, "soc_minus", Icon::Minus, false, true) {
        if app.cmd(dlink_signals::ControlCommand::SocTargetDelta(-5.0)) {
            let t = app.v.soc_hold_target;
            app.toast(format!("电量保持目标 {:.0}%", t));
        }
    }
    if theme::icon_button(ui, cv, plus, "soc_plus", Icon::Plus, false, true) {
        if app.cmd(dlink_signals::ControlCommand::SocTargetDelta(5.0)) {
            let t = app.v.soc_hold_target;
            app.toast(format!("电量保持目标 {:.0}%", t));
        }
    }
    let tv = format!("{:.0}%", target_now);
    cv.text(701.0, 800.0, Align2::CENTER_CENTER, &tv, 40.0, true, if forced_now { pal.accent } else { pal.text });
    let frac = ((target_now - 25.0) / 45.0).clamp(0.0, 1.0);
    // 滑条：可点/拖直接设定目标 SOC（5% 一档，范围 25–70）
    let track_hit = dr(548.0, 830.0, 306.0, 32.0);
    let tr = hit(ui, cv, track_hit, "soc_track");
    let thn = theme::anim_bool(cv, tr.id.with("h"), tr.hovered(), 0.12);
    let pressing = tr.clicked() || tr.is_pointer_button_down_on();
    let drag_id = egui::Id::unique("soc_drag_want");
    if pressing {
        if let Some(p) = tr.interact_pointer_pos() {
            let fx = ((cv.dp(p).x - 560.0) / 282.0).clamp(0.0, 1.0);
            let want = ((25.0 + fx * 45.0) / 5.0).round() * 5.0;
            let prev = ui.data(|d| d.get_temp::<f32>(drag_id));
            // 只在目标值变化时下发一次，拖动/只读数据源时不会每帧重复发指令
            if (want - target_now).abs() >= 0.1 && prev != Some(want) {
                ui.data_mut(|d| d.insert_temp(drag_id, want));
                if app.cmd(dlink_signals::ControlCommand::SocTargetDelta(want - target_now)) {
                    let t = app.v.soc_hold_target;
                    app.toast(format!("电量保持目标 {:.0}%", t));
                }
            }
        }
    } else if ui.data(|d| d.get_temp::<f32>(drag_id)).is_some() {
        ui.data_mut(|d| d.remove::<f32>(drag_id));
    }
    let track_y = 843.0;
    cv.fill(dr(560.0, track_y, 282.0, 6.0), 3.0, pal.track);
    cv.fill(dr(560.0, track_y, 282.0 * frac, 6.0), 3.0, pal.accent);
    let knob_x = 560.0 + 282.0 * frac;
    cv.glow(knob_x, track_y + 3.0, 26.0 + 6.0 * thn, with_alpha(pal.accent, 0.18 + 0.14 * thn));
    cv.circle(knob_x, track_y + 3.0, 11.0 + 1.5 * thn, Color32::WHITE);
    cv.circle(knob_x, track_y + 3.0, 6.4 + 0.8 * thn, pal.accent);
    cv.text(560.0, 868.0, Align2::LEFT_CENTER, "25%", 12.5, false, pal.text3);
    cv.text(842.0, 868.0, Align2::RIGHT_CENTER, "70%", 12.5, false, pal.text3);
    cv.text(701.0, 868.0, Align2::CENTER_CENTER, "拖动或点滑条直接设定", 12.5, false, pal.text3);

    let hint = if forced_now {
        "强制保电：电量低于目标时发动机发电补电，适合长途/露营用电；高速油耗略高"
    } else {
        "智能保电：优先用电，电量接近目标才发电；想留住电量跑高速/露营用外放电，切到强制保电"
    };
    cv.text_fit(68.0, 902.0, Align2::LEFT_CENTER, hint, 13.0, false, pal.text3, 824.0);

    // ================= 默认应用 =================
    let c3 = dr(944.0, 170.0, 936.0, 300.0);
    cv.card(c3, 32.0);
    cv.text(972.0, 206.0, Align2::LEFT_CENTER, "默认应用", 22.0, true, pal.text);
    let (map_name, _) = app.map_choice();
    let (music_name, _) = app.music_choice();
    let rows: [(&str, String, &'static str); 2] = [
        ("默认地图", format!("{map_name} ›"), "def_map"),
        ("默认音乐", format!("{music_name} ›"), "def_music"),
    ];
    for (i, (label, value, id)) in rows.iter().enumerate() {
        let y = 258.0 + i as f32 * 60.0;
        let r = dr(964.0, y - 24.0, 896.0, 48.0);
        let resp = hit(ui, cv, r, *id);
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        if hn > 0.01 {
            cv.fill(r, 18.0, with_alpha(pal.card_hi, 0.85 * hn));
        }
        cv.text(984.0, y, Align2::LEFT_CENTER, *label, 17.0, false, pal.text2);
        cv.text(1840.0, y, Align2::RIGHT_CENTER, value, 17.0, true, pal.accent);
        if resp.clicked() {
            if i == 0 {
                app.cycle_map();
            } else {
                app.cycle_music();
            }
        }
    }
    cv.text(984.0, 372.0, Align2::LEFT_CENTER, "点一下可在已安装的应用里循环切换；桌面 Dock 的导航 / 音乐 与应用页磁贴都会用它", 14.0, false, pal.text3);
    // 默认桌面（HOME）：app 不能自己设/取消，按钮打开系统「主屏幕」选择页 + 清偏好
    for (i, (label, id)) in [("设为默认桌面", "st_home_set"), ("取消默认桌面", "st_home_clear")].iter().enumerate() {
        let r = dr(964.0 + i as f32 * 222.0, 398.0, 210.0, 50.0);
        let resp = hit(ui, cv, r, *id);
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        if i == 0 {
            cv.fill(r, 25.0, mix(pal.accent, Color32::WHITE, 0.14 * hn));
            cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, *label, 16.0, true, Color32::WHITE);
        } else {
            cv.fill(r, 25.0, mix(pal.chip_bg(), pal.card_hi, hn));
            cv.stroke(r, 25.0, pal.card_stroke, 1.0);
            cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, *label, 16.0, false, pal.text2);
        }
        if resp.clicked() {
            if i == 0 {
                app.set_default_home();
            } else {
                app.clear_default_home();
            }
        }
    }
    let (home_txt, home_col) = match app.home_default {
        Some(true) => ("当前默认桌面：本应用", pal.good),
        Some(false) => ("当前默认桌面：其他 / 未选", pal.warn),
        None => ("当前默认桌面：未检测（PC）", pal.text3),
    };
    cv.text(1416.0, 423.0, Align2::LEFT_CENTER, home_txt, 13.5, false, home_col);

    // ================= 近 7 天能耗 =================
    let c4 = dr(944.0, 490.0, 936.0, 300.0);
    cv.card(c4, 32.0);
    cv.text(972.0, 528.0, Align2::LEFT_CENTER, "近 7 天能耗", 22.0, true, pal.text);
    let vals = app.v.week_elec_kwh100;
    let avg = vals.iter().sum::<f32>() / vals.len().max(1) as f32;
    let unit_w = cv.tw("kWh/100km", 14.0, false);
    cv.text(1852.0, 530.0, Align2::RIGHT_CENTER, "kWh/100km", 14.0, false, pal.text3);
    cv.text(1852.0 - unit_w - 16.0, 530.0, Align2::RIGHT_CENTER, &format!("日均 {avg:.1}"), 14.0, false, pal.text3);
    let max = vals.iter().fold(0.0f32, |a, b| a.max(*b)).clamp(8.0, 40.0) * 1.28;
    let x0 = 972.0;
    let area_w = 876.0;
    let bw = 64.0;
    let gap = (area_w - 7.0 * bw) / 6.0;
    let base_y = 740.0;
    let max_h = 132.0;
    cv.fill(dr(x0, base_y + 1.0, area_w, 1.5), 0.0, with_alpha(pal.text, 0.10));
    // 均值参考线（虚线）
    let avg_y = base_y - (avg / max * max_h);
    let mut sx = x0;
    while sx < x0 + area_w {
        cv.fill(dr(sx, avg_y, 10.0, 1.3), 0.65, with_alpha(pal.text2, 0.30));
        sx += 18.0;
    }
    for (i, val) in vals.iter().enumerate() {
        let x = x0 + i as f32 * (bw + gap);
        let h = (val / max * max_h).max(6.0);
        let today = i == 6;
        if today {
            cv.grad_round(dr(x, base_y - h, bw, h), 18.0, pal.accent, pal.accent2, false);
        } else {
            cv.fill(dr(x, base_y - h, bw, h), 18.0, with_alpha(pal.accent, 0.34));
        }
        cv.text(x + bw * 0.5, base_y - h - 18.0, Align2::CENTER_CENTER, &format!("{val:.1}"), 16.0, today, if today { pal.text } else { pal.text2 });
        let day = ["一", "二", "三", "四", "五", "六", "日"][i];
        cv.text(x + bw * 0.5, base_y + 22.0, Align2::CENTER_CENTER, day, 15.0, today, if today { pal.text } else { pal.text3 });
        if today {
            cv.text(x + bw * 0.5, base_y + 46.0, Align2::CENTER_CENTER, "今天", 13.0, true, pal.accent);
        }
    }

    // ================= AI 助手与更新 =================
    let c6 = dr(944.0, 804.0, 936.0, 126.0);
    cv.card(c6, 32.0);
    cv.text(972.0, 830.0, Align2::LEFT_CENTER, "AI 助手与更新", 19.0, true, pal.text);
    cv.text(972.0, 860.0, Align2::LEFT_CENTER, &format!("版本 {}", crate::update::version_line()), 13.5, false, pal.text3);
    let (st, ok) = app.upd.status_text();
    cv.text_fit(972.0, 890.0, Align2::LEFT_CENTER, &st, 14.0, false, if ok { pal.text2 } else { pal.warn }, 296.0);
    let ai_btn = dr(1286.0, 838.0, 168.0, 52.0);
    let aresp = hit(ui, cv, ai_btn, "st_ai_open");
    let ahn = theme::anim_bool(cv, aresp.id.with("h"), aresp.hovered(), 0.12);
    cv.fill(ai_btn, 26.0, mix(pal.accent, Color32::WHITE, 0.14 * ahn));
    cv.text(ai_btn.center().x, ai_btn.center().y - 1.0, Align2::CENTER_CENTER, "AI 助手", 17.0, true, Color32::WHITE);
    if aresp.clicked() {
        app.ai.open = true;
    }
    let chk = dr(1466.0, 838.0, 168.0, 52.0);
    let cresp = hit(ui, cv, chk, "st_upd_check");
    let chn = theme::anim_bool(cv, cresp.id.with("h"), cresp.hovered(), 0.12);
    let checking = matches!(app.upd.state, crate::update::UpdState::Checking);
    cv.fill(chk, 26.0, if checking { pal.chip_bg() } else { mix(pal.chip_bg(), pal.card_hi, chn) });
    cv.stroke(chk, 26.0, pal.card_stroke, 1.0);
    cv.text(chk.center().x, chk.center().y - 1.0, Align2::CENTER_CENTER, if checking { "检查中…" } else { "检查更新" }, 16.0, false, pal.text);
    if cresp.clicked() && !checking {
        app.check_update();
    }
    if let crate::update::UpdState::Newer(l) = &app.upd.state {
        let tag = l.tag.clone();
        let dl = dr(1646.0, 838.0, 202.0, 52.0);
        let dresp = hit(ui, cv, dl, "st_upd_dl");
        let dhn = theme::anim_bool(cv, dresp.id.with("h"), dresp.hovered(), 0.12);
        cv.fill(dl, 26.0, mix(pal.good, Color32::WHITE, 0.14 * dhn));
        cv.text(dl.center().x, dl.center().y - 1.0, Align2::CENTER_CENTER, &format!("下载 {tag}"), 16.0, true, Color32::WHITE);
        if dresp.clicked() {
            app.open_update_download();
        }
    }
}

/// 自定义强调色弹层：12 色相 × 鲜艳/柔和两行，点即应用（实时生效）。
pub fn accent_dialog(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let scrim = dr(0.0, 0.0, 1920.0, 1080.0);
    cv.fill(scrim, 0.0, Color32::from_black_alpha(0x66));
    if hit(ui, cv, scrim, "accent_scrim").clicked() {
        app.accent_dialog = false;
        return;
    }
    let panel = dr(440.0, 300.0, 1040.0, 470.0);
    cv.shadow(panel, 36.0);
    cv.fill(panel, 36.0, pal.sheet());
    cv.stroke(panel, 36.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);
    cv.text(476.0, 344.0, Align2::LEFT_CENTER, "自定义强调色", 24.0, true, pal.text);
    let cur = accent_rgb(app.accent);
    cv.text(1444.0, 346.0, Align2::RIGHT_CENTER, &format!("#{:06X}", cur), 15.0, false, pal.text3);

    let rows: [(&str, f32, f32); 2] = [("鲜艳", 0.88, 1.0), ("柔和", 0.45, 1.0)];
    for (row, (label, s, v)) in rows.iter().enumerate() {
        let cy = 424.0 + row as f32 * 96.0;
        cv.text(476.0, cy, Align2::LEFT_CENTER, *label, 14.0, false, pal.text3);
        for k in 0..12 {
            let cx = 540.0 + k as f32 * 76.0;
            let col = theme::hsv(k as f32 * 30.0, *s, *v);
            let r = dr(cx - 24.0, cy - 24.0, 48.0, 48.0);
            let resp = hit(ui, cv, r, ("accent_cust", row * 12 + k));
            let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
            let sel = accent_rgb(col) == cur;
            if sel || hn > 0.01 {
                cv.glow(cx, cy, 34.0 + 8.0 * hn, with_alpha(col, 0.26 + 0.22 * hn));
            }
            cv.circle(cx, cy, 21.0, col);
            if sel {
                cv.circle_stroke(cx, cy, 24.5, 2.0, Color32::WHITE);
            } else {
                cv.circle_stroke(cx, cy, 21.0, 1.5, with_alpha(Color32::WHITE, 0.25 + 0.3 * hn));
            }
            if resp.clicked() {
                app.accent = col;
                app.save_accent();
            }
        }
    }
    // 完成按钮
    let ok = dr(1300.0, 690.0, 140.0, 52.0);
    let oresp = hit(ui, cv, ok, "accent_ok");
    let oh = theme::anim_bool(cv, oresp.id.with("h"), oresp.hovered(), 0.12);
    cv.fill(ok, 26.0, mix(pal.accent, Color32::WHITE, 0.10 * oh));
    cv.text(ok.center().x, ok.center().y - 1.0, Align2::CENTER_CENTER, "完成", 18.0, true, Color32::WHITE);
    if oresp.clicked() {
        app.accent_dialog = false;
    }
    cv.text(476.0, 716.0, Align2::LEFT_CENTER, "点色块立即生效：按钮、激活页、进度条、环境光都会跟着换色", 13.5, false, pal.text3);
}

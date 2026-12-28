//! 空调面板（零层级弹层）：点 Dock 主/副驾温度数字打开。
//! 包含：主/副驾温度 ±、风量 ±、自动 / 内循环 / 除雾、主/副驾座椅加热 0–3 档、4 个快捷场景。
//! 轻点面板外空白（Dock 上方）或再点温度数字关闭。

use crate::app::App;
use crate::theme::{self, dr, hit, icon_button, mix, with_alpha, Cv, Icon};
use dlink_signals::ControlCommand;
use eframe::egui::{self, Align2, Color32};

pub fn draw(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;

    // 幕布：只盖到 Dock 上方，Dock 保持可点
    let scrim = dr(0.0, 76.0, 1920.0, 870.0);
    let sa = 0.42 * theme::ease_out_cubic((app.ac_t / 0.16).clamp(0.0, 1.0));
    cv.fill(scrim, 0.0, Color32::from_black_alpha((sa * 255.0) as u8));
    // Dock 区域只压暗（保持可点：再点温度即可收起；Dock 点击由下方判定）
    cv.fill(dr(0.0, 946.0, 1920.0, 134.0), 0.0, Color32::from_black_alpha((sa * 255.0 * 0.55) as u8));
    if hit(ui, cv, scrim, "ac_scrim").clicked() {
        app.close_ac_panel();
        return;
    }

    // 面板：22ms 上滑入场
    let e = theme::ease_out_cubic((app.ac_t / 0.22).clamp(0.0, 1.0));
    let dy = (1.0 - e) * 34.0;
    let pv = cv.shift(0.0, dy);
    let cv = &pv;

    let panel = dr(196.0, 470.0, 1528.0, 456.0);
    // 面板用不透明底（调色板 card 是 92% 透明，垫在内容后面仍会透出背景文字形成鬼影）
    cv.shadow(panel, 34.0);
    cv.fill(panel, 34.0, pal.sheet());
    cv.stroke(panel, 34.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);
    let ac = app.v.ac;

    // 标题
    cv.text(236.0, 512.0, Align2::LEFT_CENTER, "空调", 22.0, true, pal.text);
    let hint = if ac.on { "轻点面板外任意处收起".to_string() } else { "空调已关闭 · 点空调按钮开启".to_string() };
    cv.text(1676.0, 514.0, Align2::RIGHT_CENTER, &hint, 15.0, false, pal.text3);

    // ---------------- 第 1 行：三组步进器 ----------------
    let cy = 630.0;
    let stepper = |ui: &mut egui::Ui, cv: &Cv, x: f32, id_pre: &'static str, _value: &str, unit_size: f32| {
        let minus = dr(x, cy - 28.0, 56.0, 56.0);
        let plus = dr(x + 268.0, cy - 28.0, 56.0, 56.0);
        let m = icon_button(ui, cv, minus, (id_pre, "m"), Icon::Minus, false, true);
        let p = icon_button(ui, cv, plus, (id_pre, "p"), Icon::Plus, false, true);
        let _ = unit_size;
        (m, p)
    };

    // 主驾
    cv.text(236.0, 574.0, Align2::LEFT_CENTER, "主驾温度", 15.0, false, pal.text3);
    let (m, p) = stepper(ui, cv, 232.0, "ac_drv", "", 60.0);
    if m {
        app.cmd(ControlCommand::TempDelta { passenger: false, delta: -0.5 });
    }
    if p {
        app.cmd(ControlCommand::TempDelta { passenger: false, delta: 0.5 });
    }
    cv.text(232.0 + 162.0, 632.0, Align2::CENTER_CENTER, &format!("{:.1}°", ac.temp_driver), 58.0, true, if ac.on { pal.text } else { pal.text3 });

    // 副驾
    cv.text(608.0, 574.0, Align2::LEFT_CENTER, "副驾温度", 15.0, false, pal.text3);
    let (m, p) = stepper(ui, cv, 604.0, "ac_pas", "", 60.0);
    if m {
        app.cmd(ControlCommand::TempDelta { passenger: true, delta: -0.5 });
    }
    if p {
        app.cmd(ControlCommand::TempDelta { passenger: true, delta: 0.5 });
    }
    cv.text(604.0 + 162.0, 632.0, Align2::CENTER_CENTER, &format!("{:.1}°", ac.temp_passenger), 58.0, true, if ac.on { pal.text } else { pal.text3 });

    // 风量
    cv.text(980.0, 574.0, Align2::LEFT_CENTER, "风量", 15.0, false, pal.text3);
    let (m, p) = stepper(ui, cv, 976.0, "ac_fan", "", 44.0);
    if m {
        if app.cmd(ControlCommand::FanDelta(-1)) {
            app.toast(format!("风量 {} 档", app.v.ac.fan));
        }
    }
    if p {
        if !app.read_only_source() {
            // 1→…→7→1 循环（和旧 Dock 一致），空调关着先开机
            let cur = app.v.ac.fan as i32;
            let next = if cur >= 7 || cur == 0 { 1 } else { cur + 1 };
            if !app.v.ac.on {
                app.cmd(ControlCommand::ToggleAc);
            }
            let now = app.v.ac.fan as i32;
            if now != next {
                app.cmd(ControlCommand::FanDelta((next - now) as i8));
            }
            app.toast(format!("风量 {} 档", app.v.ac.fan));
        } else {
            app.toast("只读数据源 · 车控指令未下发");
        }
    }
    cv.text(976.0 + 162.0, 632.0, Align2::CENTER_CENTER, &format!("{}", ac.fan), 52.0, true, if ac.on { pal.text } else { pal.text3 });
    cv.text(976.0 + 162.0 + 34.0, 644.0, Align2::LEFT_CENTER, "档", 16.0, false, pal.text3);

    // 自动 / 内循环 / 除雾
    let toggles: [(&str, &'static str, Icon, bool); 3] = [
        ("自动", "ac_auto", Icon::Auto, ac.auto),
        ("内循环", "ac_recirc", Icon::Recirc, ac.recirc),
        ("除雾", "ac_defrost", Icon::Defrost, ac.defrost),
    ];
    for (i, (label, id, icon, on)) in toggles.iter().enumerate() {
        let x = 1316.0 + i as f32 * 70.0;
        if icon_button(ui, cv, dr(x, cy - 26.0, 52.0, 52.0), *id, *icon, *on, true) {
            match *id {
                "ac_auto" => {
                    if app.cmd(ControlCommand::ToggleAuto) {
                        let on = app.v.ac.auto;
                        app.toast(if on { "自动空调 开" } else { "自动空调 关" });
                    }
                }
                "ac_recirc" => {
                    if app.cmd(ControlCommand::ToggleRecirc) {
                        let on = app.v.ac.recirc;
                        app.toast(if on { "内循环 开" } else { "外循环 开" });
                    }
                }
                _ => {
                    if app.cmd(ControlCommand::ToggleDefrost) {
                        let on = app.v.ac.defrost;
                        app.toast(if on { "前风挡除雾 开" } else { "前风挡除雾 关" });
                    }
                }
            }
        }
        cv.text(x + 26.0, cy + 40.0, Align2::CENTER_CENTER, *label, 13.0, false, pal.text3);
    }

    // ---------------- 第 2 行：座椅加热（主/副驾 0–3 档循环） ----------------
    let ry = 730.0;
    for (i, (passenger, label)) in [(false, "主驾座椅加热"), (true, "副驾座椅加热")].iter().enumerate() {
        let lv = if *passenger { ac.seat_heat_passenger } else { ac.seat_heat_driver };
        let x = 232.0 + i as f32 * 300.0;
        if icon_button(ui, cv, dr(x, ry - 26.0, 52.0, 52.0), ("ac_seat", i), Icon::Seat, lv > 0, true) {
            if app.read_only_source() {
                app.toast("只读数据源 · 车控指令未下发");
            } else {
                let cur = lv as i32;
                let next = if cur >= 3 { 0 } else { cur + 1 };
                if app.cmd(ControlCommand::SeatHeatDelta { passenger: *passenger, delta: (next - cur) as i8 }) {
                    let nv = if *passenger { app.v.ac.seat_heat_passenger } else { app.v.ac.seat_heat_driver };
                    app.toast(if nv == 0 { format!("{label} 关") } else { format!("{label} {nv} 档") });
                }
            }
        }
        let txt = if lv == 0 { format!("{label} 关") } else { format!("{label} {lv} 档") };
        cv.text(x + 64.0, ry, Align2::LEFT_CENTER, &txt, 17.0, lv > 0, if lv > 0 { pal.text } else { pal.text2 });
    }

    // ---------------- 第 3 行：快捷场景 ----------------
    let tiles: [(&str, Icon, &str, Color32); 4] = [
        ("一键清凉", Icon::Fan, "空调 22°C · 风量 5", crate::theme::rgb(0x37D3F2)),
        ("一键温暖", Icon::Sun, "空调 26°C · 座椅加热 2", crate::theme::rgb(0xFFB020)),
        ("小憩模式", Icon::Moon, "空调 24°C · 风量 1", crate::theme::rgb(0x8C6CFF)),
        ("洗车模式", Icon::Car, "关空调 · 关内循环", crate::theme::rgb(0x2FE0A6)),
    ];
    let tw = 346.0;
    let th = 76.0;
    for (i, (title, icon, sub, col)) in tiles.iter().enumerate() {
        let x = 232.0 + i as f32 * (tw + 16.0);
        let y = 800.0;
        let r = dr(x, y, tw, th);
        let resp = hit(ui, cv, r, ("ac_scene", i));
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.14);
        let pn = theme::anim_bool(cv, resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        cv.fill(r, 20.0, mix(pal.tile, pal.card_hi, hn));
        if hn > 0.01 {
            cv.stroke(r, 20.0, with_alpha(*col, 0.55 * hn), 1.2);
        }
        cv.glow(x + 46.0, y + th * 0.5, 40.0 + 6.0 * hn, with_alpha(*col, 0.22 + 0.14 * hn));
        cv.app_badge(x + 46.0, y + th * 0.5, 48.0 + 3.0 * hn - 2.0 * pn, *icon, *col, 0.26);
        cv.text(x + 82.0, y + 26.0, Align2::LEFT_CENTER, title, 20.0, true, pal.text);
        cv.text(x + 82.0, y + 52.0, Align2::LEFT_CENTER, sub, 13.5, false, pal.text3);
        if resp.clicked() {
            apply_scene(app, i);
            app.close_ac_panel();
        }
    }
}

pub(crate) fn set_temp(app: &mut App, passenger: bool, target: f32) {
    let cur = if passenger { app.v.ac.temp_passenger } else { app.v.ac.temp_driver };
    let d = target - cur;
    if d.abs() > 0.01 {
        app.cmd(ControlCommand::TempDelta { passenger, delta: d });
    }
}

pub(crate) fn set_fan(app: &mut App, target: i32) {
    let cur = app.v.ac.fan as i32;
    if cur != target {
        app.cmd(ControlCommand::FanDelta((target - cur) as i8));
    }
}

pub(crate) fn set_seat(app: &mut App, passenger: bool, target: i32) {
    let cur = if passenger { app.v.ac.seat_heat_passenger } else { app.v.ac.seat_heat_driver } as i32;
    if cur != target {
        app.cmd(ControlCommand::SeatHeatDelta { passenger, delta: (target - cur) as i8 });
    }
}

pub(crate) fn ensure_ac(app: &mut App, on: bool) {
    if app.v.ac.on != on {
        app.cmd(ControlCommand::ToggleAc);
    }
}

pub(crate) fn ensure_recirc(app: &mut App, on: bool) {
    if app.v.ac.recirc != on {
        app.cmd(ControlCommand::ToggleRecirc);
    }
}

pub(crate) fn apply_scene(app: &mut App, idx: usize) {
    if app.read_only_source() {
        app.toast("只读数据源 · 快捷场景不可用");
        return;
    }
    match idx {
        0 => {
            ensure_ac(app, true);
            set_temp(app, false, 22.0);
            set_temp(app, true, 22.0);
            set_fan(app, 5);
            set_seat(app, false, 0);
            app.toast("一键清凉：空调 22°C · 风量 5 档");
        }
        1 => {
            ensure_ac(app, true);
            set_temp(app, false, 26.0);
            set_temp(app, true, 26.0);
            set_fan(app, 3);
            set_seat(app, false, 2);
            app.toast("一键温暖：空调 26°C · 座椅加热 2 档");
        }
        2 => {
            ensure_ac(app, true);
            set_temp(app, false, 24.0);
            set_temp(app, true, 24.0);
            set_fan(app, 1);
            set_seat(app, false, 0);
            app.toast("小憩模式：空调 24°C · 风量 1 档");
        }
        _ => {
            ensure_ac(app, false);
            ensure_recirc(app, false);
            app.toast("洗车模式：已关闭空调与内循环");
        }
    }
}

/// 供测试/键盘使用：面板是否点到了 (x,y)（设计坐标）——主要是场景按钮区。
#[allow(dead_code)]
pub fn _panel_rect() -> egui::Rect {
    dr(196.0, 470.0, 1528.0, 456.0)
}

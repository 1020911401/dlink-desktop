//! Persistent chrome: top status bar, bottom dock (AC + launcher), toast.

use crate::app::{weekday_cn, App};
use crate::theme::{self, dr, hit, icon_button, mix, with_alpha, Cv, Icon};
use dlink_signals::{ControlCommand, Gear};
use eframe::egui::{self, Align2, Color32};

pub fn status_bar(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let (hh, mm, _) = app.now_hms;
    let time = format!("{:02}:{:02}", hh, mm);
    let tr = cv.text(44.0, 40.0, Align2::LEFT_CENTER, &time, 31.0, true, pal.text);
    let date = format!("{}月{}日 {}", app.date_md.0, app.date_md.1, weekday_cn(app.weekday));
    let dr_ = cv.text(tr.max.x + 14.0, 44.0, Align2::LEFT_CENTER, &date, 18.0, false, pal.text2);
    let wx = dr_.max.x + 26.0;
    cv.icon(Icon::Sun, wx + 11.0, 42.0, 26.0, pal.warn, 0.85);
    let wtxt = format!("晴 {:.0}°C", app.v.outside_temp_c);
    cv.text(wx + 32.0, 44.0, Align2::LEFT_CENTER, &wtxt, 18.0, false, pal.text2);

    // ---------------- right cluster ----------------
    let mut x = 1876.0;

    // avatar
    let acx = x - 22.0;
    cv.circle(acx, 40.0, 22.0, pal.accent);
    cv.circle(acx, 40.0, 22.0, with_alpha(Color32::WHITE, 0.0));
    cv.text(acx, 39.0, Align2::CENTER_CENTER, "车", 17.0, true, Color32::WHITE);
    x = acx - 22.0 - 18.0;

    // theme toggle
    let theme_icon = if pal.dark { Icon::Moon } else { Icon::Sun };
    if icon_button(ui, cv, dr(x - 44.0, 18.0, 44.0, 44.0), "sb_theme", theme_icon, false, true) {
        app.cycle_theme();
    }
    x -= 44.0 + 16.0;

    // gear pill
    let gear = app.v.gear;
    let gcol = match gear {
        Gear::P => pal.good,
        Gear::D => pal.accent,
        Gear::N => pal.warn,
        Gear::R => pal.bad,
    };
    let gr = dr(x - 48.0, 21.0, 48.0, 38.0);
    cv.fill(gr, 12.0, with_alpha(gcol, if pal.dark { 0.24 } else { 0.16 }));
    cv.stroke(gr, 12.0, with_alpha(gcol, 0.5), 1.2);
    cv.text(gr.center().x, gr.center().y - 1.0, Align2::CENTER_CENTER, gear.as_str(), 23.0, true, gcol);
    x = gr.min.x - 14.0;

    // speed（平滑数值）
    let sp = format!("{:.0}", app.disp_speed);
    let unit = cv.text(x, 42.0, Align2::RIGHT_CENTER, "km/h", 13.0, false, pal.text3);
    let spr = cv.text(unit.min.x - 7.0, 40.0, Align2::RIGHT_CENTER, &sp, 28.0, true, pal.text);
    x = spr.min.x - 24.0;

    // 5G + signal
    cv.icon(Icon::Signal, x - 12.0, 40.0, 24.0, pal.text2, 0.8);
    x -= 24.0 + 6.0;
    let fiver = cv.text(x, 40.0, Align2::RIGHT_CENTER, "5G", 15.0, true, pal.text2);
    x = fiver.min.x - 18.0;

    // wifi
    cv.icon(Icon::Wifi, x - 13.0, 40.0, 27.0, pal.text2, 0.85);
    x -= 27.0 + 16.0;

    // bluetooth
    cv.icon(Icon::Bluetooth, x - 11.0, 40.0, 23.0, pal.text2, 0.85);
}

pub fn dock(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let bar = dr(40.0, 950.0, 1840.0, 108.0);
    if !cv.is_baked(bar) {
        cv.shadow(bar, 54.0);
        cv.fill(bar, 54.0, pal.dock);
        cv.stroke(bar, 54.0, pal.dock_stroke, 1.0);
    }

    let ac = app.v.ac;
    let cy = 1004.0;
    let panel_open = app.ac_panel;

    // ---------------- 主驾温度（点温度数字开/关空调面板）----------------
    let lcx = 200.0;
    cv.text(lcx, 968.0, Align2::CENTER_CENTER, "主驾", 14.0, false, pal.text2);
    let tstr = format!("{:.1}°", ac.temp_driver);
    let tcol = if !ac.on {
        pal.text3
    } else if panel_open {
        pal.accent
    } else {
        pal.text
    };
    let t_resp = hit(ui, cv, dr(lcx - 64.0, 976.0, 128.0, 64.0), "dk_temp_open");
    let th = theme::anim_bool(cv, t_resp.id.with("h"), t_resp.hovered() || panel_open, 0.12);
    if th > 0.01 {
        cv.fill(dr(lcx - 62.0, 978.0, 124.0, 58.0), 22.0, with_alpha(pal.card_hi, 0.8 * th));
    }
    cv.text(lcx, 1008.0, Align2::CENTER_CENTER, &tstr, 38.0, true, tcol);
    if t_resp.clicked() {
        app.toggle_ac_panel();
    }
    if icon_button(ui, cv, dr(lcx - 128.0, cy - 24.0, 48.0, 48.0), "dk_td_minus", Icon::Minus, false, true) {
        app.cmd(ControlCommand::TempDelta { passenger: false, delta: -0.5 });
    }
    if icon_button(ui, cv, dr(lcx + 80.0, cy - 24.0, 48.0, 48.0), "dk_td_plus", Icon::Plus, false, true) {
        app.cmd(ControlCommand::TempDelta { passenger: false, delta: 0.5 });
    }

    // ---------------- A/C + 自动（风量/内循环/除雾/座椅 都在空调面板里）----------------
    let bx = 372.0;
    let bw = 52.0;
    if icon_button(ui, cv, dr(bx, cy - 26.0, bw, bw), "dk_ac", Icon::Power, ac.on, true) {
        if app.cmd(ControlCommand::ToggleAc) {
            let on = app.v.ac.on;
            app.toast(if on { "空调 开" } else { "空调 关" });
        }
    }
    cv.text(bx + bw * 0.5, cy + 38.0, Align2::CENTER_CENTER, "空调", 14.0, false, pal.text2);
    let bx2 = bx + bw + 12.0;
    if icon_button(ui, cv, dr(bx2, cy - 26.0, bw, bw), "dk_auto", Icon::Auto, ac.auto, true) {
        if app.cmd(ControlCommand::ToggleAuto) {
            let on = app.v.ac.auto;
            app.toast(if on { "自动空调 开" } else { "自动空调 关" });
        }
    }
    cv.text(bx2 + bw * 0.5, cy + 38.0, Align2::CENTER_CENTER, "自动", 14.0, false, pal.text2);

    // ---------------- center launcher ----------------
    let home_c = egui::pos2(960.0, 996.0);
    let home_resp = hit(ui, cv, dr(960.0 - 36.0, 996.0 - 36.0, 72.0, 72.0), "dk_home");
    let h_hn = theme::anim_bool(cv, home_resp.id.with("h"), home_resp.hovered(), 0.14);
    let h_pn = theme::anim_bool(cv, home_resp.id.with("p"), home_resp.is_pointer_button_down_on(), 0.08);
    let h_rad = 32.0 + 2.0 * h_hn - 2.5 * h_pn;
    cv.glow(home_c.x, home_c.y, 78.0 + 6.0 * h_hn, with_alpha(pal.accent, 0.22 + 0.14 * h_hn));
    cv.circle(home_c.x, home_c.y, h_rad, mix(pal.accent, Color32::WHITE, 0.12 * h_hn));
    cv.icon(Icon::Home, home_c.x, home_c.y - 1.0, 30.0 * (1.0 + 0.08 * h_hn - 0.12 * h_pn), Color32::WHITE, 1.0);
    if home_resp.clicked() {
        app.set_page(0);
    }

    let items: [(f32, Icon, &str, usize); 4] = [
        (722.0, Icon::Car, "车辆", 1),
        (842.0, Icon::Nav, "导航", 0),
        (1078.0, Icon::Music, "音乐", 0),
        (1198.0, Icon::Apps, "应用", 2),
    ];
    for (x, icon, label, target) in items {
        let r = dr(x - 32.0, 964.0, 64.0, 62.0);
        let resp = hit(ui, cv, r, ("dk_item", label));
        let active = if label == "导航" || label == "音乐" { false } else { app.page == target };
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.14);
        let pn = theme::anim_bool(cv, resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        if hn > 0.01 {
            cv.fill(r, 30.0, with_alpha(pal.card_hi, 0.9 * hn));
        }
        let col = mix(if active { pal.accent } else { pal.text2 }, if active { pal.accent } else { pal.text }, hn);
        cv.icon(icon, x, 998.0, 30.0 * (1.0 + 0.08 * hn - 0.14 * pn), col, 1.0);
        cv.text(x, 1036.0, Align2::CENTER_CENTER, label, 15.0, active, if active { pal.text } else { mix(pal.text2, pal.text, hn) });
        if resp.clicked() {
            match label {
                "导航" => {
                    app.set_page(0);
                    app.launch_map();
                }
                "音乐" => {
                    app.set_page(0);
                    app.launch_music();
                }
                _ => app.set_page(target),
            }
        }
    }

    // ---------------- 副驾温度（点数字开/关空调面板）----------------
    let rcx = 1728.0;
    cv.text(rcx, 968.0, Align2::CENTER_CENTER, "副驾", 14.0, false, pal.text2);
    let pstr = format!("{:.1}°", ac.temp_passenger);
    let p_resp = hit(ui, cv, dr(rcx - 64.0, 976.0, 128.0, 64.0), "dk_temp_open_p");
    let ph = theme::anim_bool(cv, p_resp.id.with("h"), p_resp.hovered() || panel_open, 0.12);
    if ph > 0.01 {
        cv.fill(dr(rcx - 62.0, 978.0, 124.0, 58.0), 22.0, with_alpha(pal.card_hi, 0.8 * ph));
    }
    cv.text(rcx, 1008.0, Align2::CENTER_CENTER, &pstr, 38.0, true, if !ac.on { pal.text3 } else if panel_open { pal.accent } else { pal.text });
    if p_resp.clicked() {
        app.toggle_ac_panel();
    }
    if icon_button(ui, cv, dr(rcx - 128.0, cy - 24.0, 48.0, 48.0), "dk_tp_minus", Icon::Minus, false, true) {
        app.cmd(ControlCommand::TempDelta { passenger: true, delta: -0.5 });
    }
    if icon_button(ui, cv, dr(rcx + 80.0, cy - 24.0, 48.0, 48.0), "dk_tp_plus", Icon::Plus, false, true) {
        app.cmd(ControlCommand::TempDelta { passenger: true, delta: 0.5 });
    }
}

pub fn toast(_ui: &mut egui::Ui, cv: &Cv, app: &App) {
    let Some((msg, el)) = &app.toast else {
        return;
    };
    let life = 2.4;
    let a = ((el / 0.14).min(1.0)) * (((life - el) / 0.35).clamp(0.0, 1.0));
    if a <= 0.01 {
        return;
    }
    let pal = cv.pal;
    let w = cv.tw(msg, 20.0, false) + 72.0;
    // 入场：从下方 16px 上滑 + 淡入（缓出），退场淡出
    let slide = (1.0 - theme::ease_out_cubic((el / 0.2).clamp(0.0, 1.0))) * 16.0;
    let y0 = 866.0 + slide;
    let r = dr(960.0 - w * 0.5, y0, w, 54.0);
    cv.shadow(r, 27.0);
    let tbg = if pal.dark { crate::theme::rgb(0x1A1E2C) } else { crate::theme::rgb(0xFFFFFF) };
    cv.fill(r, 27.0, with_alpha(tbg, 0.96 * a));
    cv.stroke(r, 27.0, with_alpha(Color32::WHITE, if pal.dark { 0.24 } else { 0.9 } * a), 1.0);
    cv.text(960.0, y0 + 26.0, Align2::CENTER_CENTER, msg, 20.0, false, with_alpha(pal.text, a));
}


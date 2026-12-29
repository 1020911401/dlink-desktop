//! 首页（DiLink 5.0 风格：地图桌面 + 左侧竖排快捷栏 + 导航/音乐/天气三卡）
//!
//! 1920×1080 设计稿：
//!   竖排快捷栏 (24,96,92,834)：导航 音乐 电话 车辆 应用 设置
//!   导航卡 (136,96,1084,834)：整幅地图 + 路线 + 底部 ETA 条
//!   音乐卡 (1244,96,636,414)：封面 + 曲名 + 进度 + 控制
//!   天气 & 车况卡 (1244,530,636,400)：天气、电量环、续航、燃油、状态 chip
//!   底部 Dock 由 chrome.rs 画（温度/A/C/自动 + 5 个入口 + 副驾温度）

use crate::app::App;
use crate::theme::{self, dr, hit, mix, rgb, with_alpha, Cv, Icon};
use eframe::egui::{self, Align2, Color32};

pub fn draw(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    rail(ui, cv, app);
    map_card(ui, cv, app);
    music_card(ui, cv, app);
    status_card(cv, app);
}

// ---------------------------------------------------------------------------
// 左侧竖排快捷栏
// ---------------------------------------------------------------------------

fn rail(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let r = dr(24.0, 96.0, 92.0, 834.0);
    cv.card(r, 46.0);

    let items: [(Icon, &str, &str); 6] = [
        (Icon::Nav, "导航", "nav"),
        (Icon::Music, "音乐", "music"),
        (Icon::Phone, "电话", "phone"),
        (Icon::Car, "车辆", "vehicle"),
        (Icon::Apps, "应用", "apps"),
        (Icon::Settings, "设置", "settings"),
    ];
    let x = 70.0;
    for (i, (icon, label, id)) in items.iter().enumerate() {
        let y = 176.0 + i as f32 * 128.0;
        let hr = dr(28.0, y - 44.0, 84.0, 96.0);
        let resp = hit(ui, cv, hr, ("rail", *id));
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.14);
        let pn = theme::anim_bool(cv, resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        let active = (*id == "vehicle" && app.page == 1)
            || (*id == "apps" && app.page == 2)
            || (*id == "settings" && app.page == 3);
        if active {
            cv.fill(dr(x - 30.0, y - 30.0, 60.0, 60.0), 30.0, with_alpha(pal.accent, 0.20));
        } else if hn > 0.01 {
            cv.fill(dr(x - 30.0, y - 30.0, 60.0, 60.0), 30.0, with_alpha(pal.card_hi, 0.9 * hn));
        }
        let col = if active {
            pal.accent
        } else {
            mix(pal.text2, pal.text, hn.max(0.35))
        };
        cv.icon(*icon, x, y - 4.0, 28.0 * (1.0 + 0.07 * hn - 0.14 * pn), col, 1.0);
        cv.text(x, y + 26.0, Align2::CENTER_CENTER, label, 13.0, active, if active { pal.accent } else { pal.text2 });
        if resp.clicked() {
            match *id {
                "vehicle" => app.set_page(1),
                "apps" => app.set_page(2),
                "settings" => app.set_page(3),
                "nav" => {
                    app.set_page(0);
                    app.launch_map();
                }
                "music" => {
                    app.set_page(0);
                    app.launch_music();
                }
                _ => app.launch_dial(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 导航大卡：整幅地图 + 路线 + ETA
// ---------------------------------------------------------------------------

fn point_on_polyline(pts: &[(f32, f32)], t: f32) -> ((f32, f32), f32) {
    let mut total = 0.0;
    for w in pts.windows(2) {
        total += ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
    }
    let mut want = total * t.clamp(0.0, 1.0);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        if want <= seg || seg < 1e-4 {
            let k = (want / seg.max(1e-4)).clamp(0.0, 1.0);
            let ang = (b.1 - a.1).atan2(b.0 - a.0);
            return ((a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k), ang);
        }
        want -= seg;
    }
    let last = *pts.last().unwrap();
    ((last.0, last.1), 0.0)
}

fn map_card(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let card = dr(136.0, 96.0, 1084.0, 834.0);
    cv.card(card, 32.0);
    let m = cv.clip(card);

    // 顶部：左上模式胶囊 + 右上切换按钮（地图壁纸 ↔ 车模壁纸）
    let tog = dr(card.max.x - 26.0 - 156.0, 184.0, 156.0, 46.0);
    let tresp = hit(ui, cv, tog, "home_car_toggle");
    let th = theme::anim_bool(cv, tresp.id.with("h"), tresp.hovered(), 0.12);

    if app.home_car {
        car_wallpaper(ui, &m, app);
        // 左上「车模壁纸」胶囊
        let lab = dr(160.0, 122.0, 146.0, 52.0);
        m.fill(lab, 26.0, with_alpha(pal.card_hi, 0.90));
        m.stroke(lab, 26.0, pal.card_stroke, 1.0);
        m.icon(Icon::Car, 190.0, 148.0, 24.0, pal.accent2, 1.0);
        m.text(210.0, 149.0, Align2::LEFT_CENTER, "车模壁纸", 21.0, true, pal.text);
    } else {
        map_wallpaper(&m, app);
        let lab = dr(160.0, 122.0, 128.0, 52.0);
        m.fill(lab, 26.0, with_alpha(pal.card_hi, 0.90));
        m.stroke(lab, 26.0, pal.card_stroke, 1.0);
        m.icon(Icon::Nav, 190.0, 148.0, 24.0, pal.accent2, 1.0);
        m.text(210.0, 149.0, Align2::LEFT_CENTER, "导航", 21.0, true, pal.text);
    }

    // 切换按钮（两种模式都在）：地图壁纸 / 车模壁纸
    let label = if app.home_car { "地图壁纸 ›" } else { "车模壁纸 ›" };
    m.fill(tog, 23.0, mix(with_alpha(pal.card_hi, 0.90), with_alpha(pal.accent, 0.90), th));
    m.stroke(tog, 23.0, pal.card_stroke, 1.0);
    m.text(tog.center().x, tog.center().y - 1.0, Align2::CENTER_CENTER, label, 17.0, true, pal.text);
    if tresp.clicked() {
        app.home_car = !app.home_car;
        app.toast(if app.home_car { "已切到 车模壁纸（车身/车门状态）" } else { "已切到 地图壁纸" });
    }
    // 地图壁纸模式下，点卡片任意处（除右上切换按钮）→ 打开默认地图 App（高德地图车机版）
    if !app.home_car {
        let click_pos = ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None });
        if let Some(p) = click_pos {
            if cv.sr(card).contains(p) && !cv.sr(tog).contains(p) {
                app.launch_map();
            }
        }
        let hint = format!("轻点卡片打开{}", app.map_choice().0);
        m.text(card.max.x - 30.0, card.max.y - 26.0, Align2::RIGHT_CENTER, &hint, 13.5, false, with_alpha(pal.text, 0.55));
    }
}

/// 地图壁纸（原地图卡内容）
fn map_wallpaper(m: &Cv, app: &App) {
    let pal = m.pal;
    let card = dr(136.0, 96.0, 1084.0, 834.0);

    // 地图底
    m.vgrad(card, mix(pal.map_bg, pal.bg_top, 0.30), pal.map_bg);

    // 规则街区：6 列 × 5 行，街道 = 间隙
    let (pad, gap) = (26.0f32, 30.0f32);
    let cols = 6;
    let rows = 5;
    let bw = (card.width() - 2.0 * pad - (cols as f32 - 1.0) * gap) / cols as f32;
    let bh = (card.height() - 2.0 * pad - (rows as f32 - 1.0) * gap) / rows as f32;
    let x0 = card.min.x + pad;
    let y0 = card.min.y + pad;
    let street = mix(pal.map_bg, pal.map_road, 0.55);
    for c in 0..cols - 1 {
        let sx = x0 + (c + 1) as f32 * bw + c as f32 * gap + gap * 0.5;
        m.line(&[(sx, card.min.y), (sx, card.max.y)], street, gap * 0.72);
    }
    for r in 0..rows - 1 {
        let sy = y0 + (r + 1) as f32 * bh + r as f32 * gap + gap * 0.5;
        m.line(&[(card.min.x, sy), (card.max.x, sy)], street, gap * 0.72);
    }
    let sy_major = y0 + 2.0 * (bh + gap) - gap * 0.5;
    m.line(&[(card.min.x, sy_major), (card.max.x, sy_major)], pal.map_road2, 11.0);
    let sx_major = x0 + 3.0 * (bw + gap) - gap * 0.5;
    m.line(&[(sx_major, card.min.y), (sx_major, card.max.y)], pal.map_road2, 11.0);

    let cell = |c: usize, r: usize| -> (f32, f32) { (x0 + c as f32 * (bw + gap), y0 + r as f32 * (bh + gap)) };
    let (px, py) = cell(1, 1);
    m.fill(dr(px, py, bw, bh), 14.0, pal.map_park);
    let (px, py) = cell(4, 3);
    m.fill(dr(px, py, bw, bh), 14.0, pal.map_park);
    let river: &[(f32, f32)] = &[
        (card.min.x - 10.0, 470.0),
        (330.0, 520.0),
        (560.0, 470.0),
        (800.0, 520.0),
        (1040.0, 470.0),
        (card.max.x + 10.0, 500.0),
    ];
    m.line_smooth(river, pal.map_water, 30.0);
    for c in 0..cols {
        for r in 0..rows {
            if (c == 1 && r == 1) || (c == 4 && r == 3) || (c == 2 && r == 0) || (c == 0 && r == 4) {
                continue;
            }
            let (bx, by) = cell(c, r);
            m.fill(dr(bx, by, bw, bh), 12.0, pal.map_block);
        }
    }
    m.line_smooth(river, with_alpha(pal.map_water, 0.92), 26.0);

    m.text(x0 + 18.0, sy_major - 18.0, Align2::LEFT_CENTER, "宣慰大道", 15.0, true, with_alpha(pal.text, 0.82));
    m.text(sx_major + 16.0, 250.0, Align2::LEFT_CENTER, "勐泐大道", 15.0, true, with_alpha(pal.text, 0.82));
    // 澜沧江：放到河段左侧空档，避开导航路线与光晕的遮挡
    m.text(330.0, 462.0, Align2::LEFT_CENTER, "澜沧江", 15.0, true, mix(pal.map_water, Color32::WHITE, 0.66));
    // 公园绿地名（低优先级地标，颜色贴近绿地但提亮保证可读）
    m.text(x0 + bw + gap + 18.0, y0 + (bh + gap) + bh * 0.5, Align2::LEFT_CENTER, "雨林公园", 13.5, false, mix(pal.map_park, Color32::WHITE, 0.68));

    // 路线
    let route: &[(f32, f32)] = &[
        (230.0, 860.0),
        (300.0, 780.0),
        (420.0, 740.0),
        (560.0, 690.0),
        (700.0, 600.0),
        (742.0, 470.0),
        (760.0, 330.0),
        (850.0, 290.0),
        (960.0, 330.0),
        (1060.0, 300.0),
    ];
    m.line_smooth(route, with_alpha(pal.accent2, 0.22), 26.0);
    m.line_smooth(route, pal.accent2, 8.0);
    m.line_smooth(route, with_alpha(Color32::WHITE, 0.55), 2.0);
    m.circle(route[0].0, route[0].1, 10.0, Color32::WHITE);
    m.circle(route[0].0, route[0].1, 5.5, pal.accent);
    let (end, _) = point_on_polyline(route, 1.0);
    m.circle(end.0, end.1, 16.0, with_alpha(pal.bad, 0.25));
    m.circle(end.0, end.1, 10.0, pal.bad);
    m.circle(end.0, end.1, 4.0, Color32::WHITE);
    let (pos, heading) = point_on_polyline(route, 0.16 + app.nav.progress * 0.55);
    let ping = (app.t * 0.8) % 1.0;
    m.circle_stroke(pos.0, pos.1, 14.0 + ping * 26.0, 1.8, with_alpha(pal.accent, 0.55 * (1.0 - ping)));
    m.circle(pos.0, pos.1, 24.0, with_alpha(pal.accent, 0.25));
    m.circle(pos.0, pos.1, 17.0, pal.accent);
    m.icon_rot(Icon::Nav, pos.0, pos.1, 20.0, Color32::WHITE, 1.0, heading + std::f32::consts::FRAC_PI_2);

    // 右上 ETA 胶囊
    let eta = format!("{} 分钟 · {:.1} 公里", app.nav.eta_min, app.nav.dist_km);
    let ew = m.tw(&eta, 19.0, true) + 44.0;
    let er = dr(card.max.x - 26.0 - ew, 122.0, ew, 52.0);
    m.fill(er, 26.0, with_alpha(pal.accent, 0.94));
    m.text(er.center().x, 149.0, Align2::CENTER_CENTER, &eta, 19.0, true, Color32::WHITE);

    // 底部 ETA 条
    let banner = dr(card.min.x + 26.0, card.max.y - 172.0, card.width() - 52.0, 142.0);
    m.shadow(banner, 30.0);
    m.fill(banner, 30.0, with_alpha(pal.card_hi, 0.94));
    m.stroke(banner, 30.0, pal.card_stroke, 1.0);
    let eta_min = format!("{} 分钟", app.nav.eta_min);
    m.text(banner.min.x + 30.0, banner.min.y + 52.0, Align2::LEFT_CENTER, &eta_min, 52.0, true, pal.text);
    let sub = format!("{:.1} 公里 · 途经 {}", app.nav.dist_km, app.nav.road);
    m.text(banner.min.x + 30.0, banner.min.y + 104.0, Align2::LEFT_CENTER, &sub, 20.0, false, pal.text2);
    let (hh, mm, _) = app.now_hms;
    let total = hh * 60 + mm + app.nav.eta_min;
    let arrive = format!("预计 {:02}:{:02} 到达", (total / 60) % 24, total % 60);
    m.text(banner.max.x - 30.0, banner.min.y + 104.0, Align2::RIGHT_CENTER, &arrive, 17.0, false, pal.text2);
    let dw = m.tw(&app.nav.dest, 26.0, true);
    m.text(banner.max.x - 30.0, banner.min.y + 52.0, Align2::RIGHT_CENTER, &app.nav.dest, 26.0, true, pal.text);
    m.circle(banner.max.x - 30.0 - dw - 20.0, banner.min.y + 51.0, 7.0, pal.bad);
}

/// 车模壁纸：车身/车门/后备箱/天窗/遮阳帘 + 胎压 + 续航综合信息，直接画在桌面壁纸卡上
fn car_wallpaper(ui: &mut egui::Ui, m: &Cv, app: &mut App) {
    let pal = m.pal;
    let v = app.v.clone();
    let cx = 520.0f32;
    // ---- 车身俯视图（比车辆页大一号） ----
    let body = dr(cx - 150.0, 200.0, 300.0, 560.0);
    let body_col = mix(pal.card, pal.text, 0.07);
    let edge = with_alpha(pal.text, 0.22);
    // 车轮
    for (wx, wy) in [(cx - 172.0, 262.0), (cx + 152.0, 262.0), (cx - 172.0, 600.0), (cx + 152.0, 600.0)] {
        m.fill(dr(wx, wy, 20.0, 104.0), 9.0, mix(pal.card, pal.text, 0.26));
    }
    // 后视镜
    m.fill(dr(cx - 174.0, 424.0, 24.0, 40.0), 10.0, body_col);
    m.fill(dr(cx + 150.0, 424.0, 24.0, 40.0), 10.0, body_col);
    // 车身 / 座舱
    m.fill(body, 92.0, body_col);
    m.stroke(body, 92.0, edge, 2.0);
    m.fill(dr(cx - 100.0, 326.0, 200.0, 300.0), 56.0, with_alpha(pal.text, 0.06));
    // 前后挡风玻璃
    m.poly(&[(cx - 90.0, 308.0), (cx + 90.0, 308.0), (cx + 74.0, 366.0), (cx - 74.0, 366.0)], with_alpha(pal.text, 0.10));
    m.poly(&[(cx - 74.0, 560.0), (cx + 74.0, 560.0), (cx + 90.0, 618.0), (cx - 90.0, 618.0)], with_alpha(pal.text, 0.10));
    // 侧窗
    m.fill(dr(cx - 108.0, 390.0, 16.0, 150.0), 7.0, with_alpha(pal.text, 0.08));
    m.fill(dr(cx + 92.0, 390.0, 16.0, 150.0), 7.0, with_alpha(pal.text, 0.08));
    // 前舱盖 / 后备箱 线（打开→橙）
    m.fill(dr(cx - 84.0, 224.0, 168.0, 9.0), 4.5, if v.doors.hood { pal.warn } else { with_alpha(pal.text, 0.18) });
    m.fill(dr(cx - 84.0, 640.0, 168.0, 9.0), 4.5, if v.doors.trunk { pal.warn } else { with_alpha(pal.text, 0.18) });
    // 后备箱打开时：尾部上翻高亮块
    if v.doors.trunk {
        m.fill(dr(cx - 118.0, 700.0, 236.0, 16.0), 8.0, pal.warn);
        m.glow(cx, 712.0, 120.0, with_alpha(pal.warn, 0.25));
    }
    // 四门状态条（关=绿, 开=橙+光晕）
    let doors = [v.doors.fl, v.doors.fr, v.doors.rl, v.doors.rr];
    let strips = [
        dr(cx - 156.0, 388.0, 14.0, 112.0),
        dr(cx + 142.0, 388.0, 14.0, 112.0),
        dr(cx - 156.0, 512.0, 14.0, 112.0),
        dr(cx + 142.0, 512.0, 14.0, 112.0),
    ];
    for (i, r) in strips.iter().enumerate() {
        if doors[i] {
            m.glow(r.center().x, r.center().y, 46.0, with_alpha(pal.warn, 0.35));
            m.fill(*r, 7.0, pal.warn);
        } else {
            m.fill(*r, 7.0, with_alpha(pal.good, 0.38));
        }
    }
    // 天窗 / 遮阳帘（座舱中间）
    let sr = dr(cx - 58.0, 414.0, 116.0, 132.0);
    m.fill(sr, 16.0, with_alpha(Color32::WHITE, 0.06));
    m.stroke(sr, 16.0, with_alpha(Color32::WHITE, 0.14), 1.0);
    if v.sunroof > 0.0 {
        let frac = (v.sunroof / 100.0).clamp(0.0, 1.0);
        m.fill(dr(sr.min.x, sr.max.y - sr.height() * frac, sr.width(), sr.height() * frac), 14.0, with_alpha(pal.accent2, 0.45));
    }
    if v.sunshade > 0.0 {
        let frac = (v.sunshade / 100.0).clamp(0.0, 1.0);
        m.fill(dr(sr.min.x - 4.0, sr.min.y - 4.0, sr.width() + 8.0, sr.height() * frac + 4.0), 14.0, with_alpha(pal.warn, 0.55));
    }
    m.text(cx, 480.0, Align2::CENTER_CENTER, "天窗", 13.0, false, with_alpha(pal.text2, 0.9));

    // 车速 + 挡位
    m.text(cx, 620.0, Align2::CENTER_CENTER, &format!("{:.0}", app.disp_speed), 56.0, true, pal.text);
    m.text(cx, 656.0, Align2::CENTER_CENTER, "km/h", 14.0, false, pal.text3);
    let gcol = match v.gear {
        dlink_signals::Gear::P => pal.good,
        dlink_signals::Gear::D => pal.accent,
        dlink_signals::Gear::N => pal.warn,
        dlink_signals::Gear::R => pal.bad,
    };
    let gp = dr(cx - 25.0, 676.0, 50.0, 40.0);
    m.fill(gp, 13.0, with_alpha(gcol, 0.2));
    m.stroke(gp, 13.0, with_alpha(gcol, 0.55), 1.4);
    m.text(cx, 696.0, Align2::CENTER_CENTER, v.gear.as_str(), 24.0, true, gcol);

    // 胎压（四角）
    let tires = [
        (cx - 200.0, 250.0, Align2::RIGHT_CENTER, "左前"),
        (cx + 200.0, 250.0, Align2::LEFT_CENTER, "右前"),
        (cx - 196.0, 664.0, Align2::RIGHT_CENTER, "左后"),
        (cx + 192.0, 664.0, Align2::LEFT_CENTER, "右后"),
    ];
    for (i, (x, y, anchor, name)) in tires.iter().enumerate() {
        let t = v.tires[i];
        let bad = t.pressure_bar < 1.9 || t.pressure_bar > 3.0;
        let warn = bad || t.pressure_bar < 2.2 || t.pressure_bar > 2.8;
        let col = if bad { pal.bad } else if warn { pal.warn } else { pal.text };
        m.text(*x, *y, *anchor, &format!("{:.2} bar", t.pressure_bar), 22.0, true, col);
        m.text(*x, *y + 26.0, *anchor, &format!("{} · {:.0}°C", name, t.temp_c), 12.5, false, pal.text3);
    }

    // ---- 右侧：综合信息 + 快捷按钮 ----
    let rx = 816.0;
    let rr = 1194.0;
    m.text(rx, 150.0, Align2::LEFT_CENTER, "综合状态", 15.0, false, pal.text3);

    // 车门 / 后备箱 状态（竖排两枚 chip，避开右上「地图壁纸」切换按钮）
    let door_txt = if v.doors.any_open() { "车门 未关" } else { "车门 已关" };
    let dcol = if v.doors.any_open() { pal.warn } else { pal.good };
    let _ = m.chip(rx, 170.0, 38.0, door_txt, 16.0, dcol, false);
    let trunk_txt = if v.doors.trunk { "后备箱 已开" } else { "后备箱 已关" };
    let tcol = if v.doors.trunk { pal.warn } else { pal.good };
    let _ = m.chip(rx, 216.0, 38.0, trunk_txt, 16.0, tcol, false);

    // 电量 / 续航
    m.fill(dr(rx, 268.0, rr - rx, 1.0), 0.0, with_alpha(pal.text, 0.08));
    let soc_str = format!("{:.0}%", app.disp_soc);
    let sr1 = m.text(rx, 322.0, Align2::LEFT_CENTER, &soc_str, 52.0, true, pal.text);
    m.text(sr1.max.x + 12.0, 336.0, Align2::LEFT_CENTER, "电量", 17.0, false, pal.text2);
    m.text(rr, 314.0, Align2::RIGHT_CENTER, &format!("纯电续航 {:.0} km", app.disp_range), 19.0, true, pal.text);
    m.text(rr, 346.0, Align2::RIGHT_CENTER, &format!("综合续航 {:.0} km", if v.fuel_valid { v.total_range_km() } else { v.range_km }), 15.0, false, pal.text2);

    // SOC 细条
    m.fill(dr(rx, 368.0, rr - rx, 8.0), 4.0, pal.track);
    m.fill(dr(rx, 368.0, (rr - rx) * (app.disp_soc / 100.0).clamp(0.0, 1.0), 8.0), 4.0, pal.accent2);

    // 燃油
    if v.fuel_valid {
        m.text(rx, 414.0, Align2::LEFT_CENTER, &format!("燃油 {:.0}%", v.fuel_pct), 16.0, false, pal.text2);
        m.text(rr, 414.0, Align2::RIGHT_CENTER, &format!("{:.0} km", v.fuel_range_km), 18.0, true, pal.text);
        m.fill(dr(rx, 432.0, rr - rx, 8.0), 4.0, pal.track);
        m.fill(dr(rx, 432.0, (rr - rx) * (v.fuel_pct / 100.0).clamp(0.0, 1.0), 8.0), 4.0, pal.warn);
    } else {
        m.text(rx, 414.0, Align2::LEFT_CENTER, "燃油 — · 未读到信号", 15.0, false, pal.text3);
    }

    // 车身明细（文字行）
    let detail = format!(
        "天窗 {:.0}% · 遮阳帘 {:.0}% · 车窗 {:.0}/{:.0}/{:.0}/{:.0}%",
        v.sunroof, v.sunshade, v.windows[0], v.windows[1], v.windows[2], v.windows[3]
    );
    m.text(rx, 474.0, Align2::LEFT_CENTER, &detail, 15.0, false, pal.text2);

    m.fill(dr(rx, 502.0, rr - rx, 1.0), 0.0, with_alpha(pal.text, 0.08));

    // 快捷按钮：天窗 / 遮阳帘 / 后备箱
    let btns: [(&str, String, &'static str, bool); 3] = [
        ("天窗", format!("{:.0}% ›", v.sunroof), "wp_sunroof", v.sunroof > 0.0),
        ("遮阳帘", format!("{:.0}% ›", v.sunshade), "wp_sunshade", v.sunshade > 0.0),
        ("后备箱", if v.doors.trunk { "已开 ›".into() } else { "已关 ›".into() }, "wp_trunk", v.doors.trunk),
    ];
    for (i, (name, val, id, active)) in btns.iter().enumerate() {
        let y = 526.0 + i as f32 * 66.0;
        let r = dr(rx, y, rr - rx, 56.0);
        let resp = hit(ui, m, r, *id);
        let hn = theme::anim_bool(m, resp.id.with("h"), resp.hovered(), 0.12);
        m.fill(r, 20.0, mix(with_alpha(Color32::WHITE, if pal.dark { 0.07 } else { 0.55 }), with_alpha(Color32::WHITE, if pal.dark { 0.14 } else { 0.8 }), hn));
        m.stroke(r, 20.0, if *active { with_alpha(pal.warn, 0.55) } else { with_alpha(Color32::WHITE, if pal.dark { 0.12 + 0.12 * hn } else { 0.8 }) }, 1.0);
        m.text(rx + 20.0, y + 28.0, Align2::LEFT_CENTER, *name, 17.0, false, pal.text2);
        m.text(rr - 16.0, y + 28.0, Align2::RIGHT_CENTER, val, 18.0, true, if *active { pal.warn } else { pal.accent });
        if resp.clicked() {
            match *id {
                "wp_sunroof" => {
                    let cur = app.v.sunroof;
                    let next = if cur >= 100.0 { 0.0 } else { cur + 20.0 };
                    if app.cmd(dlink_signals::ControlCommand::SunroofDelta(next - cur)) {
                        app.toast(format!("天窗 {:.0}%", app.v.sunroof));
                    }
                }
                "wp_sunshade" => {
                    let cur = app.v.sunshade;
                    let next = if cur >= 100.0 { 0.0 } else { cur + 20.0 };
                    if app.cmd(dlink_signals::ControlCommand::SunshadeDelta(next - cur)) {
                        app.toast(format!("遮阳帘 {:.0}%", app.v.sunshade));
                    }
                }
                _ => {
                    if app.v.doors.trunk {
                        if app.cmd(dlink_signals::ControlCommand::ToggleTrunk) {
                            app.toast("后备箱 已关闭");
                        }
                    } else if app.read_only_source() {
                        app.toast("只读数据源 · 车控指令未下发");
                    } else {
                        app.trunk_confirm = Some(0.0);
                    }
                }
            }
        }
    }
    m.text(rx, 748.0, Align2::LEFT_CENTER, "点按钮快捷操作；天窗/遮阳帘 20% 步进，后备箱开启需二次确认", 12.5, false, pal.text3);
    m.text(rx, 776.0, Align2::LEFT_CENTER, "右上角可切回「地图壁纸」", 12.5, false, pal.text3);
}

// ---------------------------------------------------------------------------
// 音乐卡
// ---------------------------------------------------------------------------

fn music_card(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let card = dr(1244.0, 96.0, 636.0, 414.0);
    cv.card(card, 32.0);

    // 标题 + 均衡器 + 音源
    cv.text(1276.0, 138.0, Align2::LEFT_CENTER, "正在播放", 19.0, false, pal.text2);
    if app.media.playing {
        let eq_x = 1276.0 + cv.tw("正在播放", 19.0, false) + 16.0;
        for i in 0..4 {
            let ph = app.t * (5.2 + i as f32 * 0.9) + i as f32 * 1.7;
            let h = 4.0 + 8.5 * (0.5 + 0.5 * ph.sin()) * (0.62 + 0.38 * (ph * 0.37).sin().abs());
            cv.fill(dr(eq_x + i as f32 * 6.5, 146.0 - h, 3.8, h), 1.9, with_alpha(pal.accent2, 0.85));
        }
    }
    let svc = app.media.svc.clone();
    let sw = cv.tw(&svc, 15.0, false);
    cv.icon(Icon::Bluetooth, 1852.0 - sw - 16.0, 138.0, 17.0, pal.accent, 0.9);
    cv.text(1852.0, 138.0, Align2::RIGHT_CENTER, &svc, 15.0, false, pal.text2);

    // 封面
    let art = dr(1276.0, 176.0, 256.0, 256.0);
    cv.grad_round(art, 30.0, rgb(0x24408F), rgb(0x7B3FA6), true);
    // 顶部玻璃高光（内缩圆角，不溢出封面圆角）
    cv.fill(dr(art.min.x + 3.0, art.min.y + 3.0, art.width() - 6.0, 104.0), 27.0, with_alpha(Color32::WHITE, 0.09));
    cv.stroke(art, 30.0, with_alpha(Color32::WHITE, 0.22), 1.0);
    let ac = cv.clip(art);
    // 光晕用圆角矩形裁剪版：clip(art) 只裁矩形，光晕会在封面圆角外露出方块
    cv.glow_in(art, 30.0, art.max.x - 30.0, art.min.y + 26.0, 150.0, with_alpha(Color32::WHITE, 0.18));
    cv.glow_in(art, 30.0, art.min.x + 16.0, art.max.y - 16.0, 150.0, with_alpha(rgb(0x37D3F2), 0.22));
    ac.icon(Icon::Music, art.center().x, art.center().y, 104.0, with_alpha(Color32::WHITE, 0.92), 1.0);

    // 文字 + 进度 + 控制
    let x0 = 1556.0;
    let right = 1852.0;
    let bw = right - x0;
    cv.text_fit(x0, 210.0, Align2::LEFT_CENTER, &app.media.title.clone(), 32.0, true, pal.text, bw);
    let meta = format!("{} · {}", app.media.artist, app.media.album);
    cv.text_fit(x0, 250.0, Align2::LEFT_CENTER, &meta, 18.0, false, pal.text2, bw);

    // 进度条（点击/按住跳转，悬停加粗）
    let seek = dr(x0, 300.0, bw, 40.0);
    let sresp = hit(ui, cv, seek, "md_seek");
    // 真实媒体（bridge）不知道总时长（dur=0）→ 不能拖进度，只画进度轨道
    let seekable = app.media.dur > 0.0;
    if seekable && (sresp.clicked() || sresp.is_pointer_button_down_on()) {
        if let Some(p) = sresp.interact_pointer_pos() {
            let frac = ((p.x - cv.sp(x0, 0.0).x) / (bw * cv.k)).clamp(0.0, 1.0);
            app.media.pos = frac * app.media.dur;
        }
    }
    let frac = if seekable { (app.media.pos / app.media.dur).clamp(0.0, 1.0) } else { 0.0 };
    let sh = theme::anim_bool(cv, sresp.id.with("h"), sresp.hovered() || sresp.is_pointer_button_down_on(), 0.12);
    let th = 6.0 + 2.4 * sh;
    let ty = 320.0 - th * 0.5;
    cv.fill(dr(x0, ty, bw, th), th * 0.5, pal.track);
    if frac > 0.005 {
        cv.fill(dr(x0, ty, bw * frac, th), th * 0.5, pal.accent);
        let kr = 7.0 + 2.5 * sh;
        cv.glow(x0 + bw * frac, 320.0, kr * 3.0, with_alpha(pal.accent, 0.10 + 0.20 * sh));
        cv.circle(x0 + bw * frac, 320.0, kr, Color32::WHITE);
        cv.circle(x0 + bw * frac, 320.0, kr * 0.62, pal.accent);
    }
    let (pos, dur) = app.media.fmt_pos();
    cv.text(x0, 346.0, Align2::LEFT_CENTER, &pos, 14.0, false, pal.text3);
    cv.text(right, 346.0, Align2::RIGHT_CENTER, &dur, 14.0, false, pal.text3);

    // 控制：上一首 / 播放 / 下一首 / 播放列表
    let cyc = 412.0;
    if theme::icon_button(ui, cv, dr(x0 - 4.0, cyc - 26.0, 52.0, 52.0), "md_prev", Icon::Prev, false, true) {
        app.media_control("prev");
    }
    let pr = dr(x0 + 70.0, cyc - 30.0, 60.0, 60.0);
    let resp = hit(ui, cv, pr, "md_play");
    let p_hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
    let p_pn = theme::anim_bool(cv, resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
    let p_rad = 30.0 * (1.0 + 0.045 * p_hn - 0.075 * p_pn);
    cv.glow(pr.center().x, pr.center().y, p_rad * 2.2, with_alpha(pal.accent, 0.16 + 0.14 * p_hn));
    cv.circle(pr.center().x, pr.center().y, p_rad, mix(pal.accent, Color32::WHITE, 0.12 * p_hn));
    let isz = 27.0 * (1.0 + 0.05 * p_hn - 0.08 * p_pn);
    if app.media.playing {
        cv.icon(Icon::Pause, pr.center().x, pr.center().y, isz, Color32::WHITE, 1.1);
    } else {
        cv.icon(Icon::Play, pr.center().x + 2.0, pr.center().y, isz, Color32::WHITE, 1.1);
    }
    if resp.clicked() {
        app.media_control("toggle");
    }
    if theme::icon_button(ui, cv, dr(x0 + 148.0, cyc - 26.0, 52.0, 52.0), "md_next", Icon::Next, false, true) {
        app.media_control("next");
    }
    let pl = dr(right - 112.0, cyc - 22.0, 112.0, 44.0);
    let presp = hit(ui, cv, pl, "md_playlist");
    let pl_hn = theme::anim_bool(cv, presp.id.with("h"), presp.hovered(), 0.12);
    cv.fill(pl, 22.0, mix(pal.chip_bg(), pal.card_hi, pl_hn));
    cv.text(pl.center().x, pl.center().y - 1.0, Align2::CENTER_CENTER, "播放列表", 15.0, false, pal.text2);
    if presp.clicked() {
        if app.media_real {
            // 真实媒体：没有本地歌单，「播放列表」直接打开默认音乐 App
            app.launch_music();
        } else {
            app.toast("播放列表：蓝牙音乐 · 4 首");
        }
    }
}

// ---------------------------------------------------------------------------
// 天气 & 车况卡
// ---------------------------------------------------------------------------

fn status_card(cv: &Cv, app: &App) {
    let pal = cv.pal;
    let v = &app.v;
    let card = dr(1244.0, 530.0, 636.0, 400.0);
    cv.card(card, 32.0);

    // ---- 天气行 ----
    cv.icon(Icon::Sun, 1296.0, 586.0, 46.0, pal.warn, 0.9);
    cv.text(1332.0, 586.0, Align2::LEFT_CENTER, "晴", 22.0, false, pal.text2);
    let wt = format!("{:.0}°", v.outside_temp_c);
    cv.text(1372.0, 584.0, Align2::LEFT_CENTER, &wt, 44.0, true, pal.text);
    cv.text(1852.0, 586.0, Align2::RIGHT_CENTER, "车外温度", 15.0, false, pal.text2);
    cv.fill(dr(1276.0, 634.0, 572.0, 1.0), 0.0, with_alpha(pal.text, 0.08));

    // ---- 电量环 ----
    let cx = 1372.0;
    let cy = 742.0;
    let r = 64.0;
    let frac = (app.disp_soc / 100.0).clamp(0.0, 1.0);
    cv.ring(cx, cy, r, 13.0, pal.track);
    let a0 = -std::f32::consts::FRAC_PI_2;
    let a1 = a0 + frac * std::f32::consts::TAU;
    let (c0, c1) = if v.soc <= 15.0 {
        (pal.bad, mix(pal.bad, pal.warn, 0.5))
    } else if v.soc <= 30.0 {
        (pal.warn, pal.accent)
    } else {
        (pal.accent, pal.accent2)
    };
    cv.grad_arc(cx, cy, r, a0, a1, 13.0, c0, c1);
    let ex = cx + a1.cos() * r;
    let ey = cy + a1.sin() * r;
    if v.charging {
        let pulse = 0.5 + 0.5 * (app.t * 2.6).sin();
        cv.glow(ex, ey, 28.0 + 8.0 * pulse, with_alpha(c1, 0.20 + 0.22 * pulse));
    }
    cv.circle(ex, ey, 8.5, pal.card);
    cv.circle(ex, ey, 6.5, c1);
    cv.text(cx, cy - 2.0, Align2::CENTER_CENTER, &format!("{:.0}%", app.disp_soc), 34.0, true, pal.text);
    cv.text(cx, 838.0, Align2::CENTER_CENTER, &format!("纯电续航 {:.0} km", app.disp_range), 17.0, false, pal.text2);
    if v.charging {
        let txt = if v.charge_power_kw > 0.05 {
            format!("充电中 {:.1} kW", v.charge_power_kw)
        } else {
            "充电中".to_string()
        };
        let w = cv.tw(&txt, 14.0, false) + 34.0;
        cv.chip(cx - w * 0.5, 862.0, 32.0, &txt, 14.0, pal.good, false);
    } else {
        let txt = if v.gear == dlink_signals::Gear::P { "已驻车 · 未充电" } else { "行驶中 · 未充电" };
        let w = cv.tw(txt, 14.0, false) + 34.0;
        cv.chip(cx - w * 0.5, 862.0, 32.0, txt, 14.0, pal.text2, false);
    }

    // ---- 右侧：综合续航 / 燃油 / 电池 ----
    let rx = 1500.0;
    let rr = 1852.0;
    cv.text(rx, 676.0, Align2::LEFT_CENTER, "综合续航", 15.0, false, pal.text2);
    let total_km = if v.fuel_valid { v.total_range_km() } else { v.range_km };
    let tr = cv.text(rx, 720.0, Align2::LEFT_CENTER, &format!("{:.0}", total_km), 50.0, true, pal.text);
    cv.text(tr.max.x + 10.0, 734.0, Align2::LEFT_CENTER, "km", 18.0, false, pal.text2);

    if v.fuel_valid {
        cv.text(rx, 776.0, Align2::LEFT_CENTER, &format!("燃油 {:.0}%", v.fuel_pct), 17.0, false, pal.text2);
        cv.text(rr, 776.0, Align2::RIGHT_CENTER, &format!("{:.0} km", v.fuel_range_km), 19.0, true, pal.text);
        cv.fill(dr(rx, 800.0, rr - rx, 8.0), 4.0, pal.track);
        cv.fill(dr(rx, 800.0, (rr - rx) * (v.fuel_pct / 100.0).clamp(0.0, 1.0), 8.0), 4.0, pal.warn);
    } else {
        cv.text(rx, 776.0, Align2::LEFT_CENTER, "燃油 —", 17.0, false, pal.text3);
        cv.text(rr, 776.0, Align2::RIGHT_CENTER, "未读到信号", 14.0, false, pal.text3);
    }
    // 底部 chip 行：电池 / 瞬时功率 / 挡位
    let mut x = rx;
    let bc = if v.battery_kwh_valid {
        format!("电池 {:.1} kWh", v.battery_kwh_remaining)
    } else {
        "电池 —".to_string()
    };
    let c1r = cv.chip(x, 836.0, 36.0, &bc, 15.0, pal.text2, false);
    x = c1r.max.x + 10.0;
    let t2 = format!("瞬时 {:.1} kW", v.power_kw);
    let col2 = if v.power_kw >= 0.0 { pal.warn } else { pal.good };
    cv.chip(x, 836.0, 36.0, &t2, 15.0, col2, false);
}

//! 车辆状态页：左侧整车（车模 + 胎压 + 车速挡位），右侧 电池与充电 / 行程与能耗 / 车身与车窗（可快捷控制）。

use crate::app::App;
use crate::theme::{self, dr, hit, mix, with_alpha, Cv, Icon};
use dlink_signals::{ControlCommand, Gear};
use eframe::egui::{self, Align2, Color32};

pub fn draw(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let v = app.v.clone();

    // ---- 页头 ----
    cv.text(44.0, 106.0, Align2::LEFT_CENTER, "车辆状态", 34.0, true, pal.text);
    let sub = if app.src.online() {
        format!("数据源：{} · 在线", app.source_label)
    } else {
        format!("数据源：{} · 离线（等待数据）", app.source_label)
    };
    cv.text(44.0, 142.0, Align2::LEFT_CENTER, &sub, 15.0, false, pal.text2);
    let br = dr(1718.0, 88.0, 162.0, 46.0);
    let bresp = hit(ui, cv, br, "vh_back");
    cv.fill(br, 23.0, if bresp.hovered() { pal.card_hi } else { pal.chip_bg() });
    cv.icon(Icon::ChevronLeft, br.min.x + 26.0, 111.0, 16.0, pal.text2, 1.0);
    cv.text(br.min.x + 44.0, 111.0, Align2::LEFT_CENTER, "返回桌面", 16.0, false, pal.text);
    if bresp.clicked() {
        app.set_page(0);
    }

    // ======================= 左：整车 =======================
    let card = dr(40.0, 166.0, 760.0, 764.0);
    cv.card(card, 32.0);
    cv.circle(86.0, 202.0, 20.0, with_alpha(pal.accent, 0.18));
    cv.icon(Icon::Car, 86.0, 202.0, 20.0, pal.accent, 1.0);
    cv.text(118.0, 203.0, Align2::LEFT_CENTER, "整车", 22.0, true, pal.text);
    let state_txt = if v.charging {
        if v.charge_power_kw > 0.05 { format!("充电中 {:.1} kW", v.charge_power_kw) } else { "充电中".to_string() }
    } else {
        "未充电".to_string()
    };
    let sw = cv.tw(&state_txt, 14.0, false) + 30.0;
    cv.chip(card.max.x - 30.0 - sw, 185.0, 36.0, &state_txt, 14.0, if v.charging { pal.good } else { pal.text2 }, false);

    // ---- 车模俯视图 ----
    let cx = 420.0;
    let y0 = 252.0;
    let body = dr(cx - 145.0, y0, 290.0, 540.0);
    let body_col = mix(pal.card, pal.text, 0.07);
    let edge = with_alpha(pal.text, 0.22);
    for (wx, wy) in [(cx - 167.0, y0 + 62.0), (cx + 147.0, y0 + 62.0), (cx - 167.0, y0 + 386.0), (cx + 147.0, y0 + 386.0)] {
        cv.fill(dr(wx, wy, 20.0, 96.0), 9.0, mix(pal.card, pal.text, 0.26));
    }
    cv.fill(dr(cx - 168.0, y0 + 222.0, 24.0, 38.0), 10.0, body_col);
    cv.fill(dr(cx + 144.0, y0 + 222.0, 24.0, 38.0), 10.0, body_col);
    cv.fill(body, 88.0, body_col);
    cv.stroke(body, 88.0, edge, 2.0);
    cv.fill(dr(cx - 96.0, y0 + 124.0, 192.0, 290.0), 54.0, with_alpha(pal.text, 0.06));
    cv.poly(&[(cx - 86.0, y0 + 104.0), (cx + 86.0, y0 + 104.0), (cx + 70.0, y0 + 160.0), (cx - 70.0, y0 + 160.0)], with_alpha(pal.text, 0.10));
    cv.poly(&[(cx - 70.0, y0 + 388.0), (cx + 70.0, y0 + 388.0), (cx + 86.0, y0 + 444.0), (cx - 86.0, y0 + 444.0)], with_alpha(pal.text, 0.10));
    cv.fill(dr(cx - 104.0, y0 + 188.0, 15.0, 146.0), 7.0, with_alpha(pal.text, 0.08));
    cv.fill(dr(cx + 89.0, y0 + 188.0, 15.0, 146.0), 7.0, with_alpha(pal.text, 0.08));
    // 前舱盖 / 后备箱 线
    cv.fill(dr(cx - 80.0, y0 + 24.0, 160.0, 8.0), 4.0, if v.doors.hood { pal.warn } else { with_alpha(pal.text, 0.18) });
    cv.fill(dr(cx - 80.0, y0 + 444.0, 160.0, 8.0), 4.0, if v.doors.trunk { pal.warn } else { with_alpha(pal.text, 0.18) });
    if v.doors.trunk {
        cv.fill(dr(cx - 112.0, y0 + 494.0, 224.0, 14.0), 7.0, pal.warn);
        cv.glow(cx, y0 + 504.0, 110.0, with_alpha(pal.warn, 0.25));
    }
    // 四门状态条（绿=关 橙=开）
    let doors = [v.doors.fl, v.doors.fr, v.doors.rl, v.doors.rr];
    let strips = [
        dr(cx - 151.0, y0 + 188.0, 13.0, 108.0),
        dr(cx + 138.0, y0 + 188.0, 13.0, 108.0),
        dr(cx - 151.0, y0 + 306.0, 13.0, 108.0),
        dr(cx + 138.0, y0 + 306.0, 13.0, 108.0),
    ];
    for (i, r) in strips.iter().enumerate() {
        if doors[i] {
            cv.glow(r.center().x, r.center().y, 44.0, with_alpha(pal.warn, 0.35));
            cv.fill(*r, 6.5, pal.warn);
        } else {
            cv.fill(*r, 6.5, with_alpha(pal.good, 0.38));
        }
    }
    // 车速 + 挡位（车模内：座舱中部，避开后挡风玻璃色块）
    cv.text(cx, y0 + 262.0, Align2::CENTER_CENTER, &format!("{:.0}", app.disp_speed), 54.0, true, pal.text);
    cv.text(cx, y0 + 296.0, Align2::CENTER_CENTER, "km/h", 14.0, false, pal.text3);
    let gcol = match v.gear {
        Gear::P => pal.good,
        Gear::D => pal.accent,
        Gear::N => pal.warn,
        Gear::R => pal.bad,
    };
    let gp = dr(cx - 25.0, y0 + 314.0, 50.0, 40.0);
    cv.fill(gp, 13.0, with_alpha(gcol, 0.2));
    cv.stroke(gp, 13.0, with_alpha(gcol, 0.55), 1.4);
    cv.text(cx, y0 + 333.0, Align2::CENTER_CENTER, v.gear.as_str(), 24.0, true, gcol);

    // 四轮胎压（干净两行，不画引线）
    let tires = [
        (cx - 186.0, y0 + 74.0, Align2::RIGHT_CENTER, "左前"),
        (cx + 186.0, y0 + 74.0, Align2::LEFT_CENTER, "右前"),
        (cx - 186.0, y0 + 418.0, Align2::RIGHT_CENTER, "左后"),
        (cx + 186.0, y0 + 418.0, Align2::LEFT_CENTER, "右后"),
    ];
    for (i, (x, y, anchor, name)) in tires.iter().enumerate() {
        let t = v.tires[i];
        let bad = t.pressure_bar < 1.9 || t.pressure_bar > 3.0;
        let warn = bad || t.pressure_bar < 2.2 || t.pressure_bar > 2.8;
        let col = if bad { pal.bad } else if warn { pal.warn } else { pal.text };
        cv.text(*x, *y, *anchor, &format!("{:.2} bar", t.pressure_bar), 24.0, true, col);
        cv.text(*x, *y + 26.0, *anchor, &format!("{} · {:.0}°C", name, t.temp_c), 13.0, false, pal.text2);
    }
    // 图例
    cv.circle(78.0, 882.0, 5.0, with_alpha(pal.good, 0.75));
    cv.text(90.0, 882.0, Align2::LEFT_CENTER, "关闭", 12.5, false, pal.text3);
    cv.circle(150.0, 882.0, 5.0, pal.warn);
    cv.text(162.0, 882.0, Align2::LEFT_CENTER, "打开", 12.5, false, pal.text3);
    cv.text(card.max.x - 30.0, 882.0, Align2::RIGHT_CENTER, "胎压单位 bar", 12.5, false, pal.text3);

    // ======================= 右上：电池与充电 =======================
    let c1 = dr(824.0, 166.0, 1056.0, 250.0);
    cv.card(c1, 32.0);
    cv.circle(868.0, 202.0, 20.0, with_alpha(pal.accent2, 0.18));
    cv.icon(Icon::Bolt, 868.0, 202.0, 20.0, pal.accent2, 1.0);
    cv.text(900.0, 203.0, Align2::LEFT_CENTER, "电池与充电", 22.0, true, pal.text);
    let rcx = 932.0f32;
    let rcy = 304.0f32;
    let rr = 62.0f32;
    cv.ring(rcx, rcy, rr, 12.0, pal.track);
    let a0 = -std::f32::consts::FRAC_PI_2;
    let a1 = a0 + (v.soc / 100.0).clamp(0.0, 1.0) * std::f32::consts::TAU;
    let (c0, c1c) = if v.soc <= 15.0 {
        (pal.bad, mix(pal.bad, pal.warn, 0.5))
    } else if v.soc <= 30.0 {
        (pal.warn, pal.accent)
    } else {
        (pal.accent, pal.accent2)
    };
    cv.grad_arc(rcx, rcy, rr, a0, a1, 12.0, c0, c1c);
    let ex = rcx + a1.cos() * rr;
    let ey = rcy + a1.sin() * rr;
    cv.circle(ex, ey, 8.0, pal.card);
    cv.circle(ex, ey, 6.0, c1c);
    cv.text(rcx, rcy - 3.0, Align2::CENTER_CENTER, &format!("{:.0}%", v.soc), 30.0, true, pal.text);
    cv.text(rcx, rcy + 22.0, Align2::CENTER_CENTER, "SOC", 12.0, false, pal.text3);
    let cells: [(&str, String); 6] = [
        ("纯电续航", format!("{:.0} km", v.range_km)),
        ("剩余电量", if v.battery_kwh_valid { format!("{:.1} kWh", v.battery_kwh_remaining) } else { "—".into() }),
        ("电池容量", if v.battery_kwh_valid { format!("{:.1} kWh", v.battery_kwh_total) } else { "—".into() }),
        ("电池温度", format!("{:.1} °C", v.battery_temp_c)),
        (
            "充电状态",
            if v.charging {
                if v.charge_power_kw > 0.05 { format!("充电中 {:.1}kW", v.charge_power_kw) } else { "充电中".into() }
            } else {
                "未充电".into()
            },
        ),
        ("燃油", if v.fuel_valid { format!("{:.0}% · {:.0} km", v.fuel_pct, v.fuel_range_km) } else { "未读到".into() }),
    ];
    for (i, (label, value)) in cells.iter().enumerate() {
        let col = i % 3;
        let row = i / 3;
        let x = 1062.0 + col as f32 * 258.0;
        let y = 236.0 + row as f32 * 86.0;
        cv.text(x, y, Align2::LEFT_CENTER, *label, 14.0, false, pal.text3);
        let hicol = if *label == "充电状态" && v.charging { pal.good } else { pal.text };
        cv.text_fit(x, y + 34.0, Align2::LEFT_CENTER, value, 27.0, true, hicol, 240.0);
    }

    // ======================= 右中：行程与能耗 =======================
    let c2 = dr(824.0, 436.0, 1056.0, 230.0);
    cv.card(c2, 32.0);
    cv.circle(868.0, 472.0, 20.0, with_alpha(pal.accent, 0.18));
    cv.icon(Icon::Gauge, 868.0, 472.0, 20.0, pal.accent, 1.0);
    cv.text(900.0, 473.0, Align2::LEFT_CENTER, "行程与能耗", 22.0, true, pal.text);
    let cells2: [(&str, String); 8] = [
        ("今日里程", format!("{:.1} km", v.trip_km)),
        ("行驶时间", format!("{:.0} min", v.trip_min)),
        ("今日耗电", format!("{:.2} kWh", v.trip_kwh)),
        ("平均电耗", format!("{:.1} kWh/100km", v.avg_elec_kwh100)),
        ("瞬时电耗", format!("{:.1} kWh/100km", v.instant_elec_kwh100)),
        ("瞬时功率", format!("{:.1} kW", v.power_kw)),
        ("总里程", format!("{:.0} km", v.odometer_km)),
        ("EV / HEV 里程", format!("{:.0} / {:.0} km", v.ev_km_total, v.hev_km_total)),
    ];
    for (i, (label, value)) in cells2.iter().enumerate() {
        let col = i % 4;
        let row = i / 4;
        let x = 862.0 + col as f32 * 252.0;
        let y = 518.0 + row as f32 * 80.0;
        cv.text(x, y, Align2::LEFT_CENTER, *label, 14.0, false, pal.text3);
        cv.text_fit(x, y + 32.0, Align2::LEFT_CENTER, value, 24.0, true, pal.text, 236.0);
    }

    // ======================= 右下：车身与车窗（2×6 网格，可快捷控制） =======================
    let c3 = dr(824.0, 686.0, 1056.0, 244.0);
    cv.card(c3, 32.0);
    cv.circle(868.0, 720.0, 20.0, with_alpha(pal.good, 0.18));
    cv.icon(Icon::Door, 868.0, 720.0, 20.0, pal.good, 1.0);
    cv.text(900.0, 721.0, Align2::LEFT_CENTER, "车身与车窗", 22.0, true, pal.text);
    let any_open = v.doors.any_open();
    let chip_txt = if any_open { "有车门未关" } else { "车门全部关闭" };
    let cw = cv.tw(chip_txt, 14.0, false) + 30.0;
    cv.chip(1848.0 - cw, 704.0, 34.0, chip_txt, 14.0, if any_open { pal.warn } else { pal.good }, false);

    let cell_w = 159.0;
    let cell_h = 60.0;
    let gx = 854.0;
    let gy = 756.0;
    let gapx = 8.0;
    let gapy = 10.0;
    let cells3: [(&str, String, bool, Option<&'static str>); 12] = [
        ("主驾门", if v.doors.fl { "已打开" } else { "已关闭" }.into(), v.doors.fl, None),
        ("副驾门", if v.doors.fr { "已打开" } else { "已关闭" }.into(), v.doors.fr, None),
        ("左后门", if v.doors.rl { "已打开" } else { "已关闭" }.into(), v.doors.rl, None),
        ("右后门", if v.doors.rr { "已打开" } else { "已关闭" }.into(), v.doors.rr, None),
        ("后备箱", if v.doors.trunk { "已打开" } else { "已关闭" }.into(), v.doors.trunk, Some("vh_trunk")),
        ("前舱盖", if v.doors.hood { "已打开" } else { "已关闭" }.into(), v.doors.hood, None),
        ("天窗", format!("{:.0}%", v.sunroof), v.sunroof > 0.0, Some("vh_sunroof")),
        ("遮阳帘", format!("{:.0}%", v.sunshade), v.sunshade > 0.0, Some("vh_sunshade")),
        ("主驾车窗", format!("{:.0}%", v.windows[0]), v.windows[0] > 0.0, None),
        ("副驾车窗", format!("{:.0}%", v.windows[1]), v.windows[1] > 0.0, None),
        ("左后车窗", format!("{:.0}%", v.windows[2]), v.windows[2] > 0.0, None),
        ("右后车窗", format!("{:.0}%", v.windows[3]), v.windows[3] > 0.0, None),
    ];
    for (i, (name, val, warn, id)) in cells3.iter().enumerate() {
        let col = i % 6;
        let row = i / 6;
        let x = gx + col as f32 * (cell_w + gapx);
        let y = gy + row as f32 * (cell_h + gapy);
        let r = dr(x, y, cell_w, cell_h);
        let mut hn = 0.0f32;
        let mut clicked = false;
        if let Some(id) = id {
            let resp = hit(ui, cv, r, *id);
            hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
            clicked = resp.clicked();
        }
        let base = if *warn { with_alpha(pal.warn, 0.16) } else { with_alpha(Color32::WHITE, if pal.dark { 0.07 } else { 0.55 }) };
        let hot = if *warn { with_alpha(pal.warn, 0.24) } else { with_alpha(Color32::WHITE, if pal.dark { 0.13 } else { 0.75 }) };
        cv.fill(r, 16.0, mix(base, hot, hn));
        if *warn {
            cv.stroke(r, 16.0, with_alpha(pal.warn, 0.5), 1.2);
        } else {
            cv.stroke(r, 16.0, with_alpha(Color32::WHITE, if pal.dark { 0.12 + 0.14 * hn } else { 0.8 }), 1.0);
        }
        cv.text(x + 13.0, y + 19.0, Align2::LEFT_CENTER, *name, 13.0, false, pal.text2);
        let scol = if *warn { pal.warn } else { pal.text };
        cv.text(x + 13.0, y + 41.0, Align2::LEFT_CENTER, val, 19.0, true, scol);
        if id.is_some() {
            cv.text(x + cell_w - 14.0, y + 19.0, Align2::RIGHT_CENTER, "›", 18.0, true, mix(pal.text3, pal.accent, hn));
        }
        if clicked {
            match *id {
                Some("vh_trunk") => {
                    if v.doors.trunk {
                        if app.cmd(ControlCommand::ToggleTrunk) {
                            app.toast("后备箱 已关闭");
                        }
                    } else if app.read_only_source() {
                        app.toast("只读数据源 · 车控指令未下发");
                    } else {
                        app.trunk_confirm = Some(0.0);
                    }
                }
                Some("vh_sunroof") => {
                    let cur = app.v.sunroof;
                    let next = if cur >= 100.0 { 0.0 } else { cur + 20.0 };
                    if app.cmd(ControlCommand::SunroofDelta(next - cur)) {
                        app.toast(format!("天窗 {:.0}%", app.v.sunroof));
                    }
                }
                Some("vh_sunshade") => {
                    let cur = app.v.sunshade;
                    let next = if cur >= 100.0 { 0.0 } else { cur + 20.0 };
                    if app.cmd(ControlCommand::SunshadeDelta(next - cur)) {
                        app.toast(format!("遮阳帘 {:.0}%", app.v.sunshade));
                    }
                }
                _ => {}
            }
        }
    }
    cv.text(gx, 906.0, Align2::LEFT_CENTER, "点「后备箱」开/关（开启需二次确认）；点「天窗 / 遮阳帘」按 20% 步进，100% 后再点归零", 12.5, false, pal.text3);
}

/// 打开后备箱的二次安全确认弹窗（像 DiLink 原厂那样防误触）。
pub fn trunk_confirm(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;
    let scrim = dr(0.0, 76.0, 1920.0, 870.0);
    let a = theme::ease_out_cubic((app.trunk_confirm.unwrap_or(0.0) / 0.14).clamp(0.0, 1.0));
    cv.fill(scrim, 0.0, Color32::from_black_alpha((0.45 * 255.0 * a) as u8));
    if hit(ui, cv, scrim, "trunk_scrim").clicked() {
        app.trunk_confirm = None;
        return;
    }
    let panel = dr(560.0, 370.0, 800.0, 310.0);
    cv.shadow(panel, 36.0);
    cv.fill(panel, 36.0, pal.sheet());
    cv.stroke(panel, 36.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);
    // 警示图标
    cv.circle(960.0, 428.0, 30.0, with_alpha(pal.warn, 0.20));
    cv.text(960.0, 427.0, Align2::CENTER_CENTER, "!", 30.0, true, pal.warn);
    cv.text(960.0, 486.0, Align2::CENTER_CENTER, "打开后备箱？", 28.0, true, pal.text);
    cv.text(960.0, 530.0, Align2::CENTER_CENTER, "请确认车辆已停稳、后备箱后方无人无障碍", 16.0, false, pal.text2);
    // 取消
    let cancel = dr(600.0, 572.0, 300.0, 60.0);
    let cresp = hit(ui, cv, cancel, "trunk_cancel");
    let ch = theme::anim_bool(cv, cresp.id.with("h"), cresp.hovered(), 0.12);
    cv.fill(cancel, 30.0, mix(pal.chip_bg(), pal.card_hi, ch));
    cv.text(cancel.center().x, cancel.center().y - 1.0, Align2::CENTER_CENTER, "取消", 19.0, false, pal.text);
    if cresp.clicked() {
        app.trunk_confirm = None;
    }
    // 确认开启
    let ok = dr(1020.0, 572.0, 300.0, 60.0);
    let oresp = hit(ui, cv, ok, "trunk_ok");
    let oh = theme::anim_bool(cv, oresp.id.with("h"), oresp.hovered(), 0.12);
    cv.fill(ok, 30.0, mix(pal.warn, Color32::WHITE, 0.10 * oh));
    cv.text(ok.center().x, ok.center().y - 1.0, Align2::CENTER_CENTER, "确认开启", 19.0, true, Color32::WHITE);
    if oresp.clicked() {
        app.trunk_confirm = None;
        if app.cmd(ControlCommand::ToggleTrunk) {
            app.toast("后备箱 已打开");
        }
    }
}

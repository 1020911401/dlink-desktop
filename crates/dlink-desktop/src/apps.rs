//! 全部应用页：4 列 × 3 行全宽应用网格（设置已拆到独立的「设置」页 page 3）。

use crate::app::App;
use crate::theme::{self, dr, hit, mix, rgb, with_alpha, Cv, Icon};
use eframe::egui::{self, Align2};

/// 图标配色用苹果系统色（蓝/橙/绿/靛/红/青/黄/粉/灰/天蓝/红/紫）
pub const ALL_APPS: [(&str, Icon, u32, &str); 12] = [
    ("高德地图", Icon::Nav, 0x0A84FF, "地图 · 导航"),
    ("酷我音乐", Icon::Music, 0xFF9F0A, "在线音乐"),
    ("蓝牙电话", Icon::Phone, 0x30D158, "蓝牙通话"),
    ("收音机", Icon::Radio, 0x5E5CE6, "FM 调频"),
    ("行车记录仪", Icon::Record, 0xFF453A, "行车视频"),
    ("能量中心", Icon::Bolt, 0x30B0C7, "能耗 · 续航"),
    ("喜马拉雅", Icon::Mic, 0xFFD60A, "有声内容"),
    ("咪咕视频", Icon::Video, 0xFF375F, "视频"),
    ("设置", Icon::Settings, 0x8E8E93, "系统设置"),
    ("天气", Icon::Sun, 0x32ADE6, "天气预报"),
    ("日历", Icon::Calendar, 0xE5484D, "日程提醒"),
    ("相册", Icon::Gallery, 0xBF5AF2, "照片"),
];

pub fn draw(ui: &mut egui::Ui, cv: &Cv, app: &mut App) {
    let pal = cv.pal;

    // 页头
    cv.text(44.0, 106.0, Align2::LEFT_CENTER, "全部应用", 34.0, true, pal.text);
    cv.text(44.0, 142.0, Align2::LEFT_CENTER, "点按图标启动 · 共 12 个应用 · 右上角设置可改主题/默认应用", 15.0, false, pal.text3);
    // 右上：返回桌面 + 设置（进入设置页）
    let sr = dr(1540.0, 88.0, 162.0, 46.0);
    let sresp = hit(ui, cv, sr, "ap_settings");
    cv.fill(sr, 23.0, if sresp.hovered() { pal.card_hi } else { pal.chip_bg() });
    cv.icon(Icon::Settings, sr.min.x + 28.0, 111.0, 18.0, pal.text2, 1.0);
    cv.text(sr.min.x + 48.0, 111.0, Align2::LEFT_CENTER, "设置", 16.0, false, pal.text);
    if sresp.clicked() {
        app.set_page(3);
    }
    let br = dr(1718.0, 88.0, 162.0, 46.0);
    let bresp = hit(ui, cv, br, "ap_back");
    cv.fill(br, 23.0, if bresp.hovered() { pal.card_hi } else { pal.chip_bg() });
    cv.icon(Icon::ChevronLeft, br.min.x + 26.0, 111.0, 16.0, pal.text2, 1.0);
    cv.text(br.min.x + 44.0, 111.0, Align2::LEFT_CENTER, "返回桌面", 16.0, false, pal.text);
    if bresp.clicked() {
        app.set_page(0);
    }

    // 4 × 3 网格
    let gx = 40.0;
    let gy = 166.0;
    let gap = 20.0;
    let tw = (1840.0 - 3.0 * gap) / 4.0;
    let th = (764.0 - 2.0 * gap) / 3.0;
    // 第 2 个磁贴（音乐）名字跟随「默认音乐」：车机装的是汽水音乐就显示汽水音乐，不再写死酷我
    let music_name = app.music_choice().0;
    for (i, (name, icon, color, sub)) in ALL_APPS.iter().enumerate() {
        let name: &str = if i == 1 { music_name.as_str() } else { name };
        let x = gx + (i % 4) as f32 * (tw + gap);
        let y = gy + (i / 4) as f32 * (th + gap);
        let r = dr(x, y, tw, th);
        let resp = hit(ui, cv, r, ("app", i));
        let col = rgb(*color);
        let opened = app.apps_opened.as_ref().map(|(n, _)| n == name).unwrap_or(false);
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.14);
        let pn = theme::anim_bool(cv, resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        let on = if opened { hn.max(0.85) } else { hn };
        cv.fill(r, 28.0, mix(pal.tile, pal.card_hi, on));
        if on > 0.01 {
            cv.stroke(r, 28.0, with_alpha(col, 0.62 * on), 1.3);
        }
        let bcx = x + 92.0;
        let bcy = y + th * 0.5;
        cv.glow(bcx, bcy, 86.0 + 10.0 * on, with_alpha(col, 0.24 + 0.14 * on));
        cv.app_badge(bcx, bcy, 108.0 + 5.0 * on - 3.0 * pn, *icon, col, 0.30);
        cv.text_fit(x + 172.0, bcy - 18.0, Align2::LEFT_CENTER, name, 27.0, true, pal.text, tw - 220.0);
        cv.text_fit(x + 172.0, bcy + 20.0, Align2::LEFT_CENTER, sub, 15.5, false, pal.text3, tw - 220.0);
        cv.icon(Icon::ChevronRight, x + tw - 32.0 + 4.0 * on, bcy, 18.0, mix(with_alpha(pal.text2, 0.5), pal.text, on), 1.0);
        if resp.clicked() {
            match i {
                0 => app.launch_map(),
                1 => app.launch_music(),
                2 => app.launch_dial(),
                _ => {
                    app.apps_opened = Some(((*name).to_string(), 0.0));
                    app.toast(format!("正在打开 {name} …"));
                }
            }
        }
    }
}

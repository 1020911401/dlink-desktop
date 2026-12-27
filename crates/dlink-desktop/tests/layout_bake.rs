//! 回归：宽于 16:9 的屏幕上，烘焙底图必须把卡片右半边也画全（ox ≠ 0 时包围盒换算 bug）。

use dlink_desktop::theme::{self, Palette};

/// 设计坐标 → 烘焙纹理像素
fn texel_of(dx: f32, dy: f32, sw: f32, sh: f32, tw: usize, th: usize) -> (usize, usize) {
    let k = (sh / 1080.0).min(sw / 1920.0);
    let ox = sw * 0.5 - 960.0 * k;
    let oy = sh * 0.5 - 540.0 * k;
    let sx = (ox + dx * k) / (sw / tw as f32);
    let sy = (oy + dy * k) / (sh / th as f32);
    (sx as usize, sy as usize)
}

#[test]
fn bake_scene_keeps_card_right_half_on_wide_screen() {
    let pal = Palette::dark();
    let cards = theme::page_cards(3, &pal); // 设置页：右侧「默认应用」卡 944..1880 × 170..470
    // 模拟手机 20:9：逻辑 770x360 pt → 纹理 2560x1196（宽度上限 2560 会裁）
    let sw = 770.0f32;
    let sh = 360.0f32;
    let (tw, th) = (2560usize, 1196usize);
    let img = theme::bake_scene(&pal, tw, th, sw, sh, &cards);
    let px = img.pixels();
    let lum = |x: f32, y: f32| -> f32 {
        let (tx, ty) = texel_of(x, y, sw, sh, tw, th);
        let c = px[ty * tw + tx];
        (c.r() as f32 + c.g() as f32 + c.b() as f32) / 3.0
    };
    // 卡片内部右侧（设计 1850, 700）：应是玻璃卡片填充，比卡片外(1925, 700 已在设计外, 用 1905, 400 卡片外但同 y) 亮
    let inside_right = lum(1850.0, 700.0);
    let outside_right = lum(1912.0, 700.0);
    assert!(
        inside_right > outside_right + 4.0,
        "右侧卡片内部 {inside_right} 应明显亮于卡外 {outside_right}（烘焙底图把卡片右半截丢了）"
    );
    // 对照：卡片左半（1300,200）与两列之间空隙（930,200）也要有差
    let inside_left = lum(1300.0, 200.0);
    let outside_left = lum(930.0, 200.0);
    assert!(inside_left > outside_left + 4.0, "左侧卡片内部 {inside_left} vs 外 {outside_left}");
}

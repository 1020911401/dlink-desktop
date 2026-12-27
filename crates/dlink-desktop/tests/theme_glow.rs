//! 回归：圆角矩形内裁剪的光晕（`Cv::glow_in`）不能有任何顶点落在圆角之外——
//! 音乐封面的高光曾经用 `clip(art) + glow`，clip 只裁矩形，光晕在封面圆角外露出一块方形光斑。

use dlink_desktop::theme::{self, dr, Cv, Palette};
use eframe::egui::{self, Pos2, Rect};

fn sd_rrect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

#[test]
fn glow_in_vertices_stay_inside_rounded_rect() {
    let ctx = egui::Context::default();
    let pal = Palette::dark();
    let art = dr(100.0, 100.0, 200.0, 200.0); // 200×200、圆角 30：和音乐封面同形
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1080.0))),
            ..Default::default()
        },
        |ui| {
            let screen = ui.max_rect();
            let cv = Cv::new(ui, screen, pal);
            // 光晕中心贴近右上角（原 bug 的位置），半径 150 远大于封面
            cv.glow_in(
                art,
                30.0,
                art.max.x - 30.0,
                art.min.y + 26.0,
                150.0,
                theme::with_alpha(egui::Color32::WHITE, 0.18),
            );
        },
    );
    // headless：没有 GPU 后端消费纹理增量，清掉避免 TexturesDelta 的 debug 断言
    out.textures_delta.clear();
    let mut verts = 0;
    for cs in &out.shapes {
        if let egui::Shape::Mesh(m) = &cs.shape {
            for v in &m.vertices {
                verts += 1;
                let sd = sd_rrect(v.pos.x, v.pos.y, art.center().x, art.center().y, 100.0, 100.0, 30.0);
                assert!(sd <= 0.05, "光晕顶点 {:?} 落在圆角矩形外 (sd={sd:.2})", v.pos);
            }
        }
    }
    assert!(verts > 40, "没采到光晕网格顶点（verts={verts}）");
}

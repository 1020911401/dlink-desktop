//! Palette, fonts, a tiny design-space canvas (`1920×1080` units) and vector icons.

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Mesh, Pos2, Rect, Shape, Stroke, StrokeKind};

pub const BOLD_FAMILY: &str = "dl_bold";

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub fn rgba(hex: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, a)
}
/// HSV(0..360°, 0..1, 0..1) → Color32（自定义强调色色轮用）
pub fn hsv(h: f32, s: f32, v: f32) -> Color32 {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

const FONT_CANDIDATES: &[(&str, &str)] = &[
    // (regular, bold) —— 本机装了苹方（苹果设计风格，仅 PC 预览用；车机走系统字体回退）
    ("C:/Users/z/AppData/Local/Microsoft/Windows/Fonts/PingFangSC-Regular.otf",
     "C:/Users/z/AppData/Local/Microsoft/Windows/Fonts/PingFangSC-Semibold.otf"),
];

/// Install the CJK font pair. Returns a short description of what was loaded.
pub fn install_fonts(ctx: &egui::Context) -> String {
    let env_font = std::env::var("DLINK_FONT").ok();
    let mut picked: Option<(String, Vec<u8>, Option<Vec<u8>>)> = None;

    if let Some(p) = env_font {
        if let Ok(bytes) = std::fs::read(&p) {
            picked = Some((p.clone(), bytes, None));
        }
    }
    if picked.is_none() {
        for (reg, bold) in FONT_CANDIDATES {
            if let Ok(rb) = std::fs::read(reg) {
                let bb = if reg == bold { Some(rb.clone()) } else { std::fs::read(bold).ok() };
                picked = Some((reg.to_string(), rb, bb));
                break;
            }
        }
    }
    // 车机固件字体文件名各异：扫 /system/fonts 找一个含中日韩字形的
    if picked.is_none() {
        if let Ok(rd) = std::fs::read_dir("/system/fonts") {
            let mut names: Vec<String> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| {
                    let l = n.to_ascii_lowercase();
                    !l.contains("bold")
                        && (l.contains("cjk") || l.contains("fallback") || l.contains("han") || l.contains("misans") || l.contains("notosc") || l.contains("noto_sans_sc"))
                        && (l.ends_with(".ttf") || l.ends_with(".ttc") || l.ends_with(".otf"))
                })
                .collect();
            names.sort();
            for n in names {
                let p = format!("/system/fonts/{n}");
                if let Ok(bytes) = std::fs::read(&p) {
                    picked = Some((p, bytes, None));
                    break;
                }
            }
        }
    }
    let Some((path, reg_bytes, bold_bytes)) = picked else {
        return "egui default fonts (no CJK font found — set DLINK_FONT=/path/to/font.ttf)".into();
    };

    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert("dl_cn".into(), std::sync::Arc::new(egui::FontData::from_owned(reg_bytes)));
    let bold_name = if let Some(bb) = bold_bytes {
        defs.font_data.insert("dl_cn_bold".into(), std::sync::Arc::new(egui::FontData::from_owned(bb)));
        "dl_cn_bold"
    } else {
        "dl_cn"
    };
    defs.families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "dl_cn".into());
    defs.families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("dl_cn".into());
    defs.families.insert(
        FontFamily::Name(BOLD_FAMILY.into()),
        vec![bold_name.into(), "dl_cn".into()],
    );
    ctx.set_fonts(defs);
    format!("{path} (bold: {bold_name})")
}

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
    Auto,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    pub glow_a: Color32,
    pub glow_b: Color32,
    /// 额外的两团氛围色（苹果 Liquid Glass 风格的彩色背景光斑）
    pub aura_a: Color32,
    pub aura_b: Color32,
    pub card: Color32,
    pub card_hi: Color32,
    pub card_stroke: Color32,
    pub tile: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub track: Color32,
    pub dock: Color32,
    pub dock_stroke: Color32,
    pub shadow: Color32,
    pub map_bg: Color32,
    pub map_block: Color32,
    pub map_road: Color32,
    pub map_road2: Color32,
    pub map_water: Color32,
    pub map_park: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        // Apple Liquid Glass（深色）：深靛蓝底 + 蓝/紫/粉/青氛围光斑，卡片=白色 8% 玻璃 + 18% 描边
        Self {
            dark: true,
            bg_top: rgb(0x0B0D18),
            bg_bottom: rgb(0x04050A),
            glow_a: rgba(0x0A84FF, 0x54),
            glow_b: rgba(0x64D2FF, 0x30),
            aura_a: rgba(0xBF5AF2, 0x40),
            aura_b: rgba(0xFF375F, 0x24),
            card: rgba(0xFFFFFF, 0x14),
            card_hi: rgba(0xFFFFFF, 0x26),
            card_stroke: rgba(0xFFFFFF, 0x3C),
            tile: rgba(0xFFFFFF, 0x18),
            text: rgb(0xFFFFFF),
            text2: rgba(0xE8ECF6, 0xDE),
            text3: rgba(0xC7CEDE, 0xC4),
            accent: rgb(0x0A84FF),
            accent2: rgb(0x64D2FF),
            good: rgb(0x30D158),
            warn: rgb(0xFF9F0A),
            bad: rgb(0xFF453A),
            track: rgba(0xFFFFFF, 0x26),
            dock: rgba(0xFFFFFF, 0x1A),
            dock_stroke: rgba(0xFFFFFF, 0x38),
            shadow: rgba(0x000000, 0xB0),
            map_bg: rgb(0x0A0C16),
            map_block: rgb(0x141929),
            map_road: rgba(0xFFFFFF, 0x12),
            map_road2: rgba(0xFFFFFF, 0x2E),
            map_water: rgba(0x0A84FF, 0x5A),
            map_park: rgba(0x30D158, 0x2E),
        }
    }

    pub fn light() -> Self {
        // Apple Liquid Glass（浅色）：浅灰蓝底 + 柔彩光斑，卡片=白色半透明玻璃
        Self {
            dark: false,
            bg_top: rgb(0xF3F5FB),
            bg_bottom: rgb(0xDFE6F3),
            glow_a: rgba(0x0A84FF, 0x38),
            glow_b: rgba(0x64D2FF, 0x2C),
            aura_a: rgba(0xBF5AF2, 0x2C),
            aura_b: rgba(0xFF9F0A, 0x22),
            card: rgba(0xFFFFFF, 0xD9),
            card_hi: rgba(0xFFFFFF, 0xF5),
            card_stroke: rgba(0xFFFFFF, 0xE0),
            tile: rgba(0x0E1B33, 0x0F),
            text: rgb(0x0B0D14),
            text2: rgba(0x252A36, 0xD6),
            text3: rgba(0x4A5265, 0xCC),
            accent: rgb(0x007AFF),
            accent2: rgb(0x32ADE6),
            good: rgb(0x34C759),
            warn: rgb(0xFF9500),
            bad: rgb(0xFF3B30),
            track: rgba(0x0E1B33, 0x1E),
            dock: rgba(0xFFFFFF, 0xE0),
            dock_stroke: rgba(0xFFFFFF, 0xF0),
            shadow: rgba(0x0E1B33, 0x55),
            map_bg: rgb(0xE9EDF5),
            map_block: rgb(0xDDE4EF),
            map_road: rgba(0xFFFFFF, 0xF0),
            map_road2: rgba(0xFFD60A, 0xE0),
            map_water: rgba(0x64D2FF, 0xA0),
            map_park: rgba(0x34C759, 0x70),
        }
    }

    pub fn title_c(&self) -> Color32 {
        self.text
    }
    pub fn chip_bg(&self) -> Color32 {
        if self.dark { rgba(0xFFFFFF, 0x1E) } else { rgba(0x0E1B33, 0x0C) }
    }
    /// 以 base 为强调色重新派生 accent / accent2 / glow_a（按钮、激活页、进度条、环境光都用它）
    pub fn with_accent(mut self, base: Color32) -> Palette {
        self.accent = base;
        self.accent2 = mix(base, Color32::WHITE, 0.36);
        self.glow_a = with_alpha(base, if self.dark { 0.33 } else { 0.22 });
        self
    }
    /// 不透明面板底（弹层用）
    pub fn sheet(&self) -> Color32 {
        if self.dark { rgb(0x151A28) } else { rgb(0xF9FAFD) }
    }
    /// 玻璃卡片上沿高光（白）
    pub fn specular(&self) -> Color32 {
        if self.dark { rgba(0xFFFFFF, 0x2E) } else { rgba(0xFFFFFF, 0xB0) }
    }
}

/// 一张需要烘焙进底图的静态卡片（底板 + 描边 + 阴影）。
#[derive(Clone, Copy, Debug)]
pub struct CardSpec {
    pub r: Rect,
    pub radius: f32,
    pub fill: Color32,
    pub stroke: Color32,
    pub shadow: bool,
}

/// 各页面的静态卡片清单（必须与页面绘制里的矩形一致，不然卡片会画两遍）。
/// 返回顺序即绘制顺序。
pub fn page_cards(page: usize, pal: &Palette) -> Vec<CardSpec> {
    let c = |r: Rect, radius: f32| CardSpec { r, radius, fill: pal.card, stroke: pal.card_stroke, shadow: true };
    let mut v = match page {
        0 => vec![
            // 竖排快捷栏 / 导航大卡 / 音乐卡 / 天气·车况卡
            c(dr(24.0, 96.0, 92.0, 834.0), 46.0),
            c(dr(136.0, 96.0, 1084.0, 834.0), 32.0),
            c(dr(1244.0, 96.0, 636.0, 414.0), 32.0),
            c(dr(1244.0, 530.0, 636.0, 400.0), 32.0),
        ],
        3 => vec![
            // 设置页：外观(主题+强调色) / 数据源 / 保电设置（左列）；默认应用 / 近 7 天能耗（右列）
            c(dr(40.0, 170.0, 880.0, 310.0), 32.0),
            c(dr(40.0, 500.0, 880.0, 194.0), 32.0),
            c(dr(40.0, 714.0, 880.0, 216.0), 32.0),
            c(dr(944.0, 170.0, 936.0, 300.0), 32.0),
            c(dr(944.0, 490.0, 936.0, 440.0), 32.0),
        ],
        1 => vec![
            // 车辆页：整车（左，760 宽）+ 电池/行程/车身（右，x 824、1056 宽）
            c(dr(40.0, 166.0, 760.0, 764.0), 32.0),
            c(dr(824.0, 166.0, 1056.0, 250.0), 32.0),
            c(dr(824.0, 436.0, 1056.0, 230.0), 32.0),
            c(dr(824.0, 686.0, 1056.0, 244.0), 32.0),
        ],
        // 应用页：改成 4×3 全宽网格后没有卡片容器（设置已拆到 page 3）
        2 => vec![],
        _ => vec![],
    };
    // 底部 Dock 也烘焙（所有页共有）
    v.push(CardSpec {
        r: dr(40.0, 950.0, 1840.0, 108.0),
        radius: 54.0,
        fill: pal.dock,
        stroke: pal.dock_stroke,
        shadow: true,
    });
    v
}

#[inline]
fn sd_rrect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn blend(dst: &mut [f32; 3], rgb: [f32; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let a = a.min(1.0);
    dst[0] = dst[0] * (1.0 - a) + rgb[0] * a;
    dst[1] = dst[1] * (1.0 - a) + rgb[1] * a;
    dst[2] = dst[2] * (1.0 - a) + rgb[2] * a;
}

/// 把整页「静态底」烘焙成一张纹理：信箱底色 + 竖向渐变 + 四个径向光晕 + 卡片底板/描边/阴影/上沿高光。
///
/// 性能（22 款车机 CPU 弱）：背景层在 1/2 分辨率算完再双线性放大；逐像素的卡片 SDF 按行带多线程并行。
pub fn bake_scene(pal: &Palette, tex_w: usize, tex_h: usize, screen_w: f32, screen_h: f32, cards: &[CardSpec]) -> egui::ColorImage {
    #[derive(Clone, Copy)]
    struct Pre {
        x0: usize,
        x1: usize,
        y0: usize,
        y1: usize,
        cx: f32,
        cy: f32,
        hw: f32,
        hh: f32,
        rad: f32,
        fill: [f32; 3],
        fill_a: f32,
        stroke: [f32; 3],
        stroke_a: f32,
        shadow: [f32; 3],
        shadow_a: f32,
        has_shadow: bool,
    }
    let k = (screen_h / 1080.0).min(screen_w / 1920.0).max(1e-3);
    let ox = screen_w * 0.5 - 960.0 * k;
    let oy = screen_h * 0.5 - 540.0 * k;
    let sx_scale = screen_w / tex_w as f32;
    let sy_scale = screen_h / tex_h as f32;
    let px_per_design = k / sx_scale;
    let aa = px_per_design;

    let dbg = std::env::var_os("DLINK_STATS").is_some();
    let t_phase = std::time::Instant::now();
    // ---------- ① 背景（渐变 + 光晕）在 1/2 分辨率算 ----------
    let lw = (tex_w / 2).max(2);
    let lh = (tex_h / 2).max(2);
    let lsx = screen_w / lw as f32;
    let lsy = screen_h / lh as f32;
    let (bt, bb) = (pal.bg_top, pal.bg_bottom);
    let glows: [(Color32, f32, f32, f32); 4] = [
        (pal.glow_a, 200.0, 40.0, 1300.0),
        (pal.glow_b, 1780.0, 1060.0, 1050.0),
        (pal.aura_a, 1580.0, 160.0, 760.0),
        (pal.aura_b, 220.0, 960.0, 680.0),
    ];
    let glow_u: Vec<([f32; 3], f32)> = glows
        .iter()
        .map(|(g, _, _, _)| {
            let u = g.to_srgba_unmultiplied();
            ([u[0] as f32, u[1] as f32, u[2] as f32], u[3] as f32 / 255.0)
        })
        .collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 12);
    let mut low: Vec<[f32; 3]> = vec![[0.0; 3]; lw * lh];
    {
        // 背景逐行按行带并行（单线程算 960×540 要 20+ ms）
        let bg_band = ((lh + threads * 4 - 1) / (threads * 4)).max(8);
        std::thread::scope(|sc| {
            let mut start = 0usize;
            for chunk in low.chunks_mut(bg_band * lw) {
                let rows = chunk.len() / lw;
                let y_start = start;
                start += rows;
                let glow_u = &glow_u;
                sc.spawn(move || {
                    for r in 0..rows {
                        let ty = y_start + r;
                        let dy = ((ty as f32 + 0.5) * lsy - oy) / k;
                        let row = &mut chunk[r * lw..(r + 1) * lw];
                        for (tx, slot) in row.iter_mut().enumerate() {
                            let dx = ((tx as f32 + 0.5) * lsx - ox) / k;
                            let mut c = [bb.r() as f32, bb.g() as f32, bb.b() as f32];
                            if (0.0..=1920.0).contains(&dx) && (0.0..=1080.0).contains(&dy) {
                                let t = (dy / 1080.0).clamp(0.0, 1.0);
                                c = [
                                    bt.r() as f32 + (bb.r() as f32 - bt.r() as f32) * t,
                                    bt.g() as f32 + (bb.g() as f32 - bt.g() as f32) * t,
                                    bt.b() as f32 + (bb.b() as f32 - bt.b() as f32) * t,
                                ];
                            }
                            for (gi, (_, gx, gy, gr)) in glows.iter().enumerate() {
                                let (grgb, ga) = glow_u[gi];
                                if ga <= 0.0 {
                                    continue;
                                }
                                let d = ((dx - gx).powi(2) + (dy - gy).powi(2)).sqrt();
                                if d < *gr {
                                    let a = ga * (1.0 - d / *gr);
                                    c[0] = c[0] * (1.0 - a) + grgb[0] * a;
                                    c[1] = c[1] * (1.0 - a) + grgb[1] * a;
                                    c[2] = c[2] * (1.0 - a) + grgb[2] * a;
                                }
                            }
                            *slot = c;
                        }
                    }
                });
            }
        });
    }

    // ---------- ② 预计算每张卡片的像素包围盒与颜色 ----------
    if dbg {
        eprintln!("[stats]   bake.bg {:.1} ms", t_phase.elapsed().as_secs_f32() * 1000.0);
    }
    let shadow_u = pal.shadow.to_srgba_unmultiplied();
    let mut pre: Vec<Pre> = Vec::with_capacity(cards.len());
    for card in cards {
        let fill_u = card.fill.to_srgba_unmultiplied();
        let stroke_u = card.stroke.to_srgba_unmultiplied();
        let grow_max = if card.shadow { 4.0 * 3.2 + 6.0 } else { 2.0 };
        let br = card.r.expand(grow_max);
        pre.push(Pre {
            x0: ((ox + br.min.x * k) / sx_scale).floor().max(0.0) as usize,
            x1: ((ox + br.max.x * k) / sx_scale).ceil().min(tex_w as f32) as usize,
            y0: ((oy + br.min.y * k) / sy_scale).floor().max(0.0) as usize,
            y1: ((oy + br.max.y * k) / sy_scale).ceil().min(tex_h as f32) as usize,
            cx: card.r.center().x,
            cy: card.r.center().y,
            hw: card.r.width() * 0.5,
            hh: card.r.height() * 0.5,
            rad: card.radius.min(card.r.width() * 0.5).min(card.r.height() * 0.5),
            fill: [fill_u[0] as f32, fill_u[1] as f32, fill_u[2] as f32],
            fill_a: fill_u[3] as f32 / 255.0,
            stroke: [stroke_u[0] as f32, stroke_u[1] as f32, stroke_u[2] as f32],
            stroke_a: stroke_u[3] as f32 / 255.0,
            shadow: [shadow_u[0] as f32, shadow_u[1] as f32, shadow_u[2] as f32],
            shadow_a: shadow_u[3] as f32 / 255.0,
            has_shadow: card.shadow,
        });
    }

    // ---------- ③ 全分辨率：可分离双线性放大 + 卡片 SDF + 直接写 Color32（按行带多线程） ----------
    // 每像素只做「2 次读 + 1 次插值」，转换与卡片合成都在同一遍里完成，不再开 24 MB 的 f32 缓冲。
    let t_phase3 = std::time::Instant::now();
    let xs: Vec<(usize, usize, f32)> = (0..tex_w)
        .map(|tx| {
            let fx = ((tx as f32 + 0.5) * lw as f32 / tex_w as f32 - 0.5).clamp(0.0, (lw - 1) as f32);
            let x0 = fx.floor() as usize;
            (x0, (x0 + 1).min(lw - 1), fx - x0 as f32)
        })
        .collect();
    let mut out: Vec<Color32> = vec![Color32::BLACK; tex_w * tex_h];
    let band_rows = ((tex_h + threads * 4 - 1) / (threads * 4)).max(16);
    std::thread::scope(|sc| {
        let mut start = 0usize;
        for chunk in out.chunks_mut(band_rows * tex_w) {
            let rows = chunk.len() / tex_w;
            let y_start = start;
            start += rows;
            let pre_ref = &pre;
            let low_ref = &low;
            let xs_ref = &xs;
            sc.spawn(move || {
                let mut rowl: Vec<[f32; 3]> = vec![[0.0; 3]; lw]; // low 两行垂直插值结果
                let mut rowf: Vec<[f32; 3]> = vec![[0.0; 3]; tex_w]; // 当前输出行的浮点颜色
                for r in 0..rows {
                    let ty = y_start + r;
                    let fy = ((ty as f32 + 0.5) * lh as f32 / tex_h as f32 - 0.5).clamp(0.0, (lh - 1) as f32);
                    let y0l = fy.floor() as usize;
                    let y1l = (y0l + 1).min(lh - 1);
                    let wy = fy - y0l as f32;
                    // 垂直插值（lw 次）→ 水平插值（tex_w 次）
                    let (la, lb) = (&low_ref[y0l * lw..y0l * lw + lw], &low_ref[y1l * lw..y1l * lw + lw]);
                    for i in 0..lw {
                        let (a, b) = (la[i], lb[i]);
                        rowl[i] = [a[0] + (b[0] - a[0]) * wy, a[1] + (b[1] - a[1]) * wy, a[2] + (b[2] - a[2]) * wy];
                    }
                    for tx in 0..tex_w {
                        let (x0l, x1l, wx) = xs_ref[tx];
                        let (a, b) = (rowl[x0l], rowl[x1l]);
                        rowf[tx] = [a[0] + (b[0] - a[0]) * wx, a[1] + (b[1] - a[1]) * wx, a[2] + (b[2] - a[2]) * wx];
                    }
                    for c in pre_ref.iter() {
                        if ty < c.y0 || ty >= c.y1 {
                            continue;
                        }
                        let dy = ((ty as f32 + 0.5) * sy_scale - oy) / k;
                        for tx in c.x0..c.x1.min(tex_w) {
                            let dx = ((tx as f32 + 0.5) * sx_scale - ox) / k;
                            let px = &mut rowf[tx];
                            if c.has_shadow && c.shadow_a > 0.02 {
                                let g = 1.5;
                                let sd_sh = sd_rrect(dx, dy - 3.2, c.cx, c.cy, c.hw + g, c.hh + g, c.rad + g);
                                let t = (1.0 - sd_sh / 13.0).clamp(0.0, 1.0);
                                let cov = (0.5 - sd_sh / aa).clamp(0.0, 1.0);
                                blend(px, c.shadow, c.shadow_a * 0.50 * (t * t * (3.0 - 2.0 * t)) * cov);
                            }
                            let sd = sd_rrect(dx, dy, c.cx, c.cy, c.hw, c.hh, c.rad);
                            if sd < aa * 2.0 {
                                let cov = (0.5 - sd / aa).clamp(0.0, 1.0);
                                blend(px, c.fill, c.fill_a * cov);
                                if sd < 0.0 {
                                    let top = c.cy - c.hh;
                                    let tt = ((dy - top) / 64.0).clamp(0.0, 1.0);
                                    if tt < 1.0 {
                                        blend(px, [255.0, 255.0, 255.0], 0.07 * (1.0 - tt) * (1.0 - tt) * (-sd / 2.0).min(1.0));
                                    }
                                }
                                let sd_px = sd * px_per_design;
                                let hw_px = 0.5 * px_per_design;
                                let scov = (hw_px + 0.5 - sd_px.abs()).clamp(0.0, 1.0);
                                blend(px, c.stroke, c.stroke_a * scov);
                            }
                        }
                    }
                    let o = &mut chunk[r * tex_w..(r + 1) * tex_w];
                    for tx in 0..tex_w {
                        let p = rowf[tx];
                        o[tx] = Color32::from_rgb(
                            p[0].round().clamp(0.0, 255.0) as u8,
                            p[1].round().clamp(0.0, 255.0) as u8,
                            p[2].round().clamp(0.0, 255.0) as u8,
                        );
                    }
                }
            });
        }
    });
    if dbg {
        eprintln!("[stats]   bake.full {:.1} ms (upsample+cards+convert)", t_phase3.elapsed().as_secs_f32() * 1000.0);
    }
    egui::ColorImage::new([tex_w, tex_h], out)
}

pub fn resolve_palette(mode: ThemeMode, night_now: bool) -> Palette {
    match mode {
        ThemeMode::Dark => Palette::dark(),
        ThemeMode::Light => Palette::light(),
        ThemeMode::Auto => {
            if night_now {
                Palette::dark()
            } else {
                Palette::light()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------------

/// Design rect helper (`1920×1080` design units).
pub fn dr(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h))
}

#[derive(Clone)]
pub struct Cv {
    pub p: egui::Painter,
    pub ctx: egui::Context,
    pub k: f32,
    pub o: Pos2,
    pub pal: Palette,
    /// 已经烘焙进底图纹理的卡片矩形（`card()` 遇到它们直接跳过）。
    pub baked: Vec<Rect>,
}

impl Cv {
    /// Root canvas mapped onto the central panel's rect (letterboxed, scaled).
    pub fn new(ui: &egui::Ui, screen: Rect, pal: Palette) -> Self {
        let k = (screen.height() / 1080.0).min(screen.width() / 1920.0);
        let o = screen.center() - egui::vec2(960.0 * k, 540.0 * k);
        Self {
            p: ui.painter().clone(),
            ctx: ui.ctx().clone(),
            k,
            o,
            pal,
            baked: Vec::new(),
        }
    }

    /// 该矩形是否已经画进烘焙底图（比较容差 0.6 设计单位）。
    pub fn is_baked(&self, r: Rect) -> bool {
        self.baked.iter().any(|b| (b.min - r.min).length() < 0.6 && (b.max - r.max).length() < 0.6)
    }

    pub fn clip(&self, r: Rect) -> Self {
        let mut c = self.clone();
        c.p = self.p.with_clip_rect(self.sr(r).intersect(self.p.clip_rect()));
        c
    }

    pub fn sp(&self, x: f32, y: f32) -> Pos2 {
        self.o + egui::vec2(x * self.k, y * self.k)
    }

    /// 平移后的画布（切页滑入动画用：设计坐标里的元素整体平移 dx/dy）。
    pub fn shift(&self, dx: f32, dy: f32) -> Cv {
        let mut c = self.clone();
        c.o = self.o + egui::vec2(dx * self.k, dy * self.k);
        c
    }

    pub fn sr(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.sp(r.min.x, r.min.y), self.sp(r.max.x, r.max.y))
    }

    pub fn font(&self, size: f32, bold: bool) -> FontId {
        let fam = if bold {
            FontFamily::Name(BOLD_FAMILY.into())
        } else {
            FontFamily::Proportional
        };
        FontId::new(size * self.k, fam)
    }

    // ---- fills ----

    pub fn fill(&self, r: Rect, radius: f32, color: Color32) {
        if color.a() == 0 {
            return;
        }
        self.p.rect_filled(self.sr(r), radius * self.k, color);
    }

    pub fn stroke(&self, r: Rect, radius: f32, color: Color32, w: f32) {
        self.p.rect_stroke(
            self.sr(r),
            radius * self.k,
            Stroke::new(w * self.k, color),
            StrokeKind::Inside,
        );
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, color: Color32) {
        self.p.circle_filled(self.sp(cx, cy), r * self.k, color);
    }

    pub fn circle_stroke(&self, cx: f32, cy: f32, r: f32, w: f32, color: Color32) {
        self.p.circle_stroke(self.sp(cx, cy), r * self.k, Stroke::new(w * self.k, color));
    }

    /// Soft drop shadow under a rounded card (layered translucent rounded rects).
    pub fn shadow(&self, r: Rect, radius: f32) {
        let a = self.pal.shadow.a() as f32 / 255.0;
        if a <= 0.01 {
            return;
        }
        for i in 1..=4u8 {
            let grow = i as f32 * 3.2;
            let rr = r.expand(grow * 0.6).translate(egui::vec2(0.0, grow * 0.5));
            let col = with_alpha(self.pal.shadow, a * 0.22 * (1.0 - i as f32 / 5.5));
            self.p.rect_filled(self.sr(rr), (radius + grow) * self.k, col);
        }
    }

    /// The standard glass card. 已烘焙进底图的卡片直接跳过（阴影/底板/描边都不再画）。
    pub fn card(&self, r: Rect, radius: f32) {
        if self.is_baked(r) {
            return;
        }
        self.shadow(r, radius);
        self.fill(r, radius, self.pal.card);
        self.stroke(r, radius, self.pal.card_stroke, 1.0);
    }

    /// Vertical linear gradient (square corners — use for screen bg or inside clipped cards).
    pub fn vgrad(&self, r: Rect, top: Color32, bottom: Color32) {
        let sr = self.sr(r);
        let mut m = Mesh::default();
        let i = m.vertices.len() as u32;
        m.colored_vertex(sr.left_top(), top);
        m.colored_vertex(sr.right_top(), top);
        m.colored_vertex(sr.left_bottom(), bottom);
        m.colored_vertex(sr.right_bottom(), bottom);
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i + 1, i + 3, i + 2);
        self.p.add(Shape::mesh(m));
    }

    /// Horizontal linear gradient (square corners).
    pub fn hgrad(&self, r: Rect, left: Color32, right: Color32) {
        let sr = self.sr(r);
        let mut m = Mesh::default();
        let i = m.vertices.len() as u32;
        m.colored_vertex(sr.left_top(), left);
        m.colored_vertex(sr.right_top(), right);
        m.colored_vertex(sr.left_bottom(), left);
        m.colored_vertex(sr.right_bottom(), right);
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i + 1, i + 3, i + 2);
        self.p.add(Shape::mesh(m));
    }

    /// Rounded-rect linear gradient (horizontal or vertical) via a triangle fan.
    pub fn grad_round(&self, r: Rect, radius: f32, c0: Color32, c1: Color32, horizontal: bool) {
        let rad = radius.min(r.width().min(r.height()) * 0.5).max(0.0);
        let mut pts: Vec<Pos2> = Vec::new();
        let corners = [
            (r.min.x + rad, r.min.y + rad, std::f32::consts::PI, 1.5 * std::f32::consts::PI),
            (r.max.x - rad, r.min.y + rad, 1.5 * std::f32::consts::PI, std::f32::consts::TAU),
            (r.max.x - rad, r.max.y - rad, 0.0, 0.5 * std::f32::consts::PI),
            (r.min.x + rad, r.max.y - rad, 0.5 * std::f32::consts::PI, std::f32::consts::PI),
        ];
        for (cx, cy, a0, a1) in corners {
            let segs = if rad <= 0.01 { 1 } else { 6 };
            for i in 0..=segs {
                let a = a0 + (a1 - a0) * i as f32 / segs as f32;
                pts.push(self.sp(cx + a.cos() * rad, cy + a.sin() * rad));
            }
        }
        let mut m = Mesh::default();
        m.colored_vertex(self.sr(r).center(), mix(c0, c1, 0.5));
        for p in &pts {
            let dx = ((p.x - r.min.x) / r.width().max(1e-3)).clamp(0.0, 1.0);
            let dy = ((p.y - r.min.y) / r.height().max(1e-3)).clamp(0.0, 1.0);
            let t = if horizontal { dx } else { dy };
            m.colored_vertex(*p, mix(c0, c1, t));
        }
        let n = pts.len() as u32;
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        self.p.add(Shape::mesh(m));
    }

    /// Radial glow: center `color` fading to transparent at `r`.
    pub fn glow(&self, cx: f32, cy: f32, r: f32, color: Color32) {
        let c = self.sp(cx, cy);
        let edge = with_alpha(color, 0.0);
        let mut m = Mesh::default();
        m.colored_vertex(c, color);
        let n = 40;
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * r * self.k, edge);
        }
        for i in 0..n as u32 {
            m.add_triangle(0, 1 + i, 2 + i);
        }
        self.p.add(Shape::mesh(m));
    }

    /// 圆角矩形内裁剪的径向光晕：每条射线的扇形顶点都收进圆角矩形的 SDF 内（二分求交），
    /// 所以光晕不会像 `clip(r) + glow` 那样在圆角外露出一块方形光斑。
    pub fn glow_in(&self, r: Rect, radius: f32, cx: f32, cy: f32, rad: f32, color: Color32) {
        if color.a() == 0 || rad <= 0.0 || !r.contains(Pos2::new(cx, cy)) {
            return;
        }
        let rr = radius.min(r.width().min(r.height()) * 0.5).max(0.0);
        let hw = r.width() * 0.5;
        let hh = r.height() * 0.5;
        let (ccx, ccy) = (r.center().x, r.center().y);
        let a0 = color.a() as f32 / 255.0;
        let inside = |x: f32, y: f32| sd_rrect(x, y, ccx, ccy, hw, hh, rr) <= 0.0;
        let n = 48usize;
        let mut m = Mesh::default();
        m.colored_vertex(self.sp(cx, cy), color);
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (ux, uy) = (a.cos(), a.sin());
            let (t, alpha) = if inside(cx + ux * rad, cy + uy * rad) {
                (rad, 0.0)
            } else {
                let (mut lo, mut hi) = (0.0f32, rad);
                for _ in 0..18 {
                    let mid = (lo + hi) * 0.5;
                    if inside(cx + ux * mid, cy + uy * mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                (lo, a0 * (1.0 - lo / rad).max(0.0))
            };
            m.colored_vertex(self.sp(cx + ux * t, cy + uy * t), with_alpha(color, alpha));
        }
        for i in 0..n as u32 {
            m.add_triangle(0, 1 + i, 2 + i);
        }
        self.p.add(Shape::mesh(m));
    }

    // ---- lines & arcs ----

    pub fn line(&self, pts: &[(f32, f32)], color: Color32, w: f32) {
        let ps: Vec<Pos2> = pts.iter().map(|(x, y)| self.sp(*x, *y)).collect();
        self.p.add(Shape::line(ps, Stroke::new(w * self.k, color)));
    }

    pub fn line_smooth(&self, pts: &[(f32, f32)], color: Color32, w: f32) {
        // Subdivide with a Catmull-Rom-ish chaikin pass for softer polylines.
        let mut cur: Vec<(f32, f32)> = pts.to_vec();
        for _ in 0..1 {
            let mut next = Vec::with_capacity(cur.len() * 2);
            if cur.len() < 2 {
                break;
            }
            next.push(cur[0]);
            for w2 in cur.windows(2) {
                let (a, b) = (w2[0], w2[1]);
                next.push((a.0 * 0.75 + b.0 * 0.25, a.1 * 0.75 + b.1 * 0.25));
                next.push((a.0 * 0.25 + b.0 * 0.75, a.1 * 0.25 + b.1 * 0.75));
            }
            next.push(*cur.last().unwrap());
            cur = next;
        }
        self.line(&cur, color, w);
    }

    pub fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32, color: Color32) {
        let seg = (((a1 - a0).abs() / 0.16).ceil() as usize).max(2);
        let pts: Vec<Pos2> = (0..=seg)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / seg as f32;
                self.sp(cx + a.cos() * r, cy + a.sin() * r)
            })
            .collect();
        self.p.add(Shape::line(pts, Stroke::new(w * self.k, color)));
    }

    pub fn ring(&self, cx: f32, cy: f32, r: f32, w: f32, color: Color32) {
        self.arc(cx, cy, r, 0.0, std::f32::consts::TAU, w, color);
    }

    /// Arc painted as a colour gradient (for the SOC ring).
    #[allow(clippy::too_many_arguments)]
    pub fn grad_arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32, c0: Color32, c1: Color32) {
        let segs = (((a1 - a0).abs()) / 0.09).ceil().max(2.0) as usize;
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let col = mix(c0, c1, (t0 + t1) * 0.5);
            self.arc(cx, cy, r, a0 + (a1 - a0) * t0, a0 + (a1 - a0) * t1 + 0.01, w, col);
        }
    }

    /// Pill label. `filled = true` → solid colour with white text.
    #[allow(clippy::too_many_arguments)]
    pub fn chip(&self, x: f32, y: f32, h: f32, text: &str, size: f32, color: Color32, filled: bool) -> Rect {
        let pad = h * 0.62;
        let w = self.tw(text, size, false) + pad * 2.0;
        let r = dr(x, y, w, h);
        if filled {
            self.fill(r, h * 0.5, color);
            self.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, text, size, true, Color32::WHITE);
        } else {
            self.fill(r, h * 0.5, with_alpha(color, if self.pal.dark { 0.18 } else { 0.12 }));
            self.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, text, size, false, color);
        }
        r
    }
    /// Width a chip would take (without drawing).
    pub fn chip_w(&self, h: f32, text: &str, size: f32) -> f32 {
        self.tw(text, size, false) + h * 0.62 * 2.0
    }

    pub fn poly(&self, pts: &[(f32, f32)], color: Color32) {
        let ps: Vec<Pos2> = pts.iter().map(|(x, y)| self.sp(*x, *y)).collect();
        self.p
            .add(Shape::convex_polygon(ps, color, Stroke::NONE));
    }

    // ---- text ----

    pub fn dp(&self, p: Pos2) -> Pos2 {
        Pos2::new((p.x - self.o.x) / self.k, (p.y - self.o.y) / self.k)
    }

    pub fn text(&self, x: f32, y: f32, anchor: Align2, s: &str, size: f32, bold: bool, color: Color32) -> Rect {
        let pos = self.sp(x, y);
        let rect = self.p.text(pos, anchor, s, self.font(size, bold), color);
        Rect::from_min_max(self.dp(rect.min), self.dp(rect.max))
    }

    /// Text clipped so it never exceeds `max_w` design units (ellipsis).
    pub fn text_fit(&self, x: f32, y: f32, anchor: Align2, s: &str, size: f32, bold: bool, color: Color32, max_w: f32) -> Rect {
        let w = self.tw(s, size, bold);
        if w <= max_w {
            return self.text(x, y, anchor, s, size, bold, color);
        }
        let mut cut = s.to_string();
        while cut.chars().count() > 1 {
            cut.pop();
            let cand = format!("{}…", cut);
            if self.tw(&cand, size, bold) <= max_w {
                return self.text(x, y, anchor, &cand, size, bold, color);
            }
        }
        self.text(x, y, anchor, s, size, bold, color)
    }

    pub fn tw(&self, s: &str, size: f32, bold: bool) -> f32 {
        let galley = self.p.layout_no_wrap(s.to_string(), self.font(size, bold), Color32::WHITE);
        galley.size().x / self.k
    }

    pub fn wrap(&self, x: f32, y: f32, max_w: f32, s: &str, size: f32, bold: bool, color: Color32) -> Rect {
        let galley = self.p.layout(s.to_string(), self.font(size, bold), color, max_w * self.k);
        let pos = self.sp(x, y);
        let y_size = galley.size().y / self.k;
        self.p.galley(pos, galley, color);
        Rect::from_min_size(Pos2::new(x, y), egui::vec2(max_w, y_size))
    }

    /// iOS 26 风格圆角方形应用图标：双色纵向渐变 + 顶部高光胶囊 + 亮边框 + 白色图形。
    pub fn app_badge(&self, cx: f32, cy: f32, size: f32, icon: Icon, base: Color32, dim: f32) {
        let r = dr(cx - size * 0.5, cy - size * 0.5, size, size);
        let top = mix(base, Color32::WHITE, 0.24);
        let bot = mix(base, Color32::BLACK, dim);
        self.grad_round(r, size * 0.27, top, bot, false);
        // 顶部高光弧
        self.fill(
            dr(cx - size * 0.40, cy - size * 0.455, size * 0.80, size * 0.30),
            size * 0.15,
            with_alpha(Color32::WHITE, 0.20),
        );
        self.stroke(r, size * 0.27, with_alpha(Color32::WHITE, 0.30), 1.0);
        self.icon(icon, cx, cy + size * 0.02, size * 0.54, Color32::WHITE, 1.05);
    }

    // ---- icons ----

    pub fn icon(&self, kind: Icon, cx: f32, cy: f32, size: f32, color: Color32, weight: f32) {
        self.icon_rot(kind, cx, cy, size, color, weight, 0.0)
    }

    /// Vector icon drawn in a `[-1,1]²` design box of `size` (px at 1080p).
    pub fn icon_rot(&self, kind: Icon, cx: f32, cy: f32, size: f32, color: Color32, weight: f32, rot: f32) {
        let half = size * 0.5;
        let rotp = |x: f32, y: f32| -> (f32, f32) {
            if rot == 0.0 {
                (cx + x * half, cy + y * half)
            } else {
                let (s, c) = rot.sin_cos();
                (cx + (x * c - y * s) * half, cy + (x * s + y * c) * half)
            }
        };
        let p = |x: f32, y: f32| rotp(x, y);
        let lw = (size * 0.085 * weight).max(1.2);
        let line = |pts: &[(f32, f32)]| {
            let t: Vec<(f32, f32)> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
            self.line(&t, color, lw);
        };
        let poly = |pts: &[(f32, f32)]| {
            let t: Vec<(f32, f32)> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
            self.poly(&t, color);
        };
        let dot = |x: f32, y: f32, r: f32| {
            let (ax, ay) = p(x, y);
            self.circle(ax, ay, r * half, color);
        };
        let ring = |x: f32, y: f32, r: f32| {
            let (ax, ay) = p(x, y);
            self.circle_stroke(ax, ay, r * half, lw, color);
        };
        let arc = |r: f32, a0: f32, a1: f32| {
            let seg = 16;
            let pts: Vec<(f32, f32)> = (0..=seg)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / seg as f32;
                    p(a.cos() * r, a.sin() * r)
                })
                .collect();
            self.line(&pts, color, lw);
        };
        // small tick helper: line from (x0,y0) filled
        macro_rules! l {
            ($($x:expr, $y:expr);+ $(;)?) => { line(&[$(($x, $y)),+]) };
        }
        match kind {
            Icon::Nav => {
                poly(&[(0.0, -0.92), (0.78, 0.86), (0.0, 0.46), (-0.78, 0.86)]);
            }
            Icon::Music => {
                l![0.42, 0.62; 0.42, -0.78; 0.86, -0.52; 0.86, 0.36];
                dot(0.2, 0.64, 0.25);
                dot(0.64, 0.4, 0.25);
                // fill note heads
                let (ax, ay) = p(0.2, 0.64);
                self.circle(ax, ay, 0.24 * half, color);
                let (bx, by) = p(0.64, 0.4);
                self.circle(bx, by, 0.24 * half, color);
            }
            Icon::Phone => {
                // 听筒：粗 C 形弧（开口向右）+ 两端圆头
                let rr = 0.58f32;
                let seg = 28;
                let pts: Vec<(f32, f32)> = (0..=seg)
                    .map(|i| {
                        let a = 0.85 + (std::f32::consts::TAU - 1.7) * i as f32 / seg as f32;
                        p(a.cos() * rr, a.sin() * rr)
                    })
                    .collect();
                self.line(&pts, color, lw * 2.7);
                dot(0.85f32.cos() * rr, 0.85f32.sin() * rr, 0.26);
                dot(0.85f32.cos() * rr, -0.85f32.sin() * rr, 0.26);
            }
            Icon::Radio => {
                self.stroke_icon_rect(cx, cy, size, color, weight, 0.78, -0.3, 0.7, 1.25, 0.22, rot);
                ring(-0.3, 0.25, 0.32);
                l![-0.55, -0.55; 0.45, -0.95];
            }
            Icon::Record => {
                // 行车记录仪：机身 + 镜头圈 + 支架
                self.stroke_icon_rect(cx, cy, size, color, weight, -0.86, -0.30, 1.72, 0.82, 0.24, rot);
                ring(0.0, 0.1, 0.30);
                dot(0.0, 0.1, 0.11);
                l![-0.5, -0.72; -0.5, -0.3];
                l![0.5, -0.72; 0.5, -0.3];
                l![-0.5, -0.72; 0.5, -0.72];
            }
            Icon::Bolt => {
                poly(&[(0.18, -0.95), (-0.58, 0.1), (-0.08, 0.1), (-0.22, 0.95), (0.58, -0.18), (0.06, -0.18)]);
            }
            Icon::Mic => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.3, -0.88, 0.6, 1.2, 0.62, rot);
                arc(0.52, 0.15, std::f32::consts::PI - 0.15);
                l![0.0, 0.52; 0.0, 0.86];
                l![-0.32, 0.86; 0.32, 0.86];
            }
            Icon::Video => {
                self.stroke_icon_rect(cx, cy, size, color, weight, 0.0, 0.0, 1.56, 1.16, 0.28, rot);
                poly(&[(-0.2, -0.32), (0.42, 0.08), (-0.2, 0.48)]);
            }
            Icon::Settings => {
                // 设置：三条滑杆
                for (yy, kx) in [(-0.5f32, -0.22f32), (0.0, 0.26), (0.5, -0.05)] {
                    l![-0.86, yy; 0.86, yy];
                    dot(kx, yy, 0.20);
                }
            }
            Icon::Sun => {
                // 天气：太阳 + 云
                ring(-0.28, -0.30, 0.30);
                for k in 0..8 {
                    let a = k as f32 / 8.0 * std::f32::consts::TAU;
                    l![-0.28 + a.cos() * 0.50, -0.30 + a.sin() * 0.50; -0.28 + a.cos() * 0.76, -0.30 + a.sin() * 0.76];
                }
                dot(-0.14, 0.38, 0.30);
                dot(0.22, 0.26, 0.38);
                dot(0.54, 0.40, 0.26);
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.2, 0.36, 0.8, 0.32, 0.16, 0.0);
            }
            Icon::Moon => {
                // crescent: outer arc + inner arc
                let mut pts: Vec<(f32, f32)> = Vec::new();
                for i in 0..=20 {
                    let a = (-1.1 + 2.3 * i as f32 / 20.0) + 2.6;
                    pts.push((a.cos() * 0.78, a.sin() * 0.78));
                }
                for i in (0..=20).rev() {
                    let a = -1.0 + 2.1 * i as f32 / 20.0;
                    pts.push((0.42 + a.cos() * 0.66, a.sin() * 0.66));
                }
                poly(&pts);
            }
            Icon::Calendar => {
                self.stroke_icon_rect(cx, cy, size, color, weight, 0.0, -0.2, 1.5, 1.2, 0.22, rot);
                l![-0.75, -0.35; 0.75, -0.35];
                l![-0.38, -0.62; -0.38, -0.2];
                l![0.38, -0.62; 0.38, -0.2];
                l![-0.4, 0.2; -0.4, 0.42; -0.18, 0.42; -0.18, 0.2; -0.4, 0.2];
                l![0.18, 0.2; 0.18, 0.42; 0.4, 0.42; 0.4, 0.2; 0.18, 0.2];
            }
            Icon::Gallery => {
                self.stroke_icon_rect(cx, cy, size, color, weight, 0.0, 0.0, 1.5, 1.3, 0.24, rot);
                dot(-0.42, -0.3, 0.14);
                l![-0.62, 0.5; -0.12, -0.12; 0.22, 0.24; 0.44, 0.02; 0.64, 0.4];
            }
            Icon::Home => {
                l![-0.82, -0.05; 0.0, -0.85; 0.82, -0.05];
                l![-0.58, -0.2; -0.58, 0.72; 0.58, 0.72; 0.58, -0.2];
                l![-0.16, 0.72; -0.16, 0.22; 0.16, 0.22; 0.16, 0.72];
            }
            Icon::Car => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.86, -0.42, 1.72, 0.9, 0.3, rot);
                // windshield
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.36, -0.62, 1.2, 0.22, 0.08, rot);
                // wheels
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.92, -0.62, 0.2, 0.42, 0.06, rot);
                self.icon_round_rect(cx, cy, size, color, 0.0, 0.72, -0.62, 0.2, 0.42, 0.06, rot);
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.92, 0.2, 0.2, 0.42, 0.06, rot);
                self.icon_round_rect(cx, cy, size, color, 0.0, 0.72, 0.2, 0.2, 0.42, 0.06, rot);
                // rear window
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.36, 0.42, 1.2, 0.2, 0.08, rot);
            }
            Icon::Apps => {
                for (x, y) in [(-0.42, -0.42), (0.42, -0.42), (-0.42, 0.42), (0.42, 0.42)] {
                    self.icon_round_rect(cx, cy, size, color, 0.0, x, y, 0.62, 0.62, 0.2, 0.0);
                }
            }
            Icon::Wifi => {
                arc(0.86, -std::f32::consts::FRAC_PI_2 - 0.85, -std::f32::consts::FRAC_PI_2 + 0.85);
                arc(0.56, -std::f32::consts::FRAC_PI_2 - 0.85, -std::f32::consts::FRAC_PI_2 + 0.85);
                dot(0.0, 0.62, 0.15);
            }
            Icon::Signal => {
                for (i, h) in [0.35f32, 0.5, 0.65, 0.8].iter().enumerate() {
                    let x = -0.66 + i as f32 * 0.44;
                    self.icon_round_rect(cx, cy, size, color, 0.0, x, 0.9 - *h * 2.0, 0.26, *h * 2.0, 0.08, 0.0);
                }
            }
            Icon::Bluetooth => {
                l![0.0, -0.86; 0.0, 0.86];
                l![-0.48, -0.42; 0.0, -0.86; 0.48, -0.42; -0.48, 0.42; 0.0, 0.86; 0.48, 0.42; -0.48, -0.42];
            }
            Icon::ChevronLeft => {
                l![0.28, -0.62; -0.32, 0.0; 0.28, 0.62];
            }
            Icon::ChevronRight => {
                l![-0.28, -0.62; 0.32, 0.0; -0.28, 0.62];
            }
            Icon::Play => {
                poly(&[(-0.42, -0.62), (0.62, 0.0), (-0.42, 0.62)]);
            }
            Icon::Pause => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.44, -0.56, 0.3, 1.12, 0.1, rot);
                self.icon_round_rect(cx, cy, size, color, 0.0, 0.14, -0.56, 0.3, 1.12, 0.1, rot);
            }
            Icon::Next => {
                poly(&[(-0.6, -0.55), (0.1, 0.0), (-0.6, 0.55)]);
                self.icon_round_rect(cx, cy, size, color, 0.0, 0.24, -0.55, 0.24, 1.1, 0.1, rot);
            }
            Icon::Prev => {
                poly(&[(0.6, -0.55), (-0.1, 0.0), (0.6, 0.55)]);
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.48, -0.55, 0.24, 1.1, 0.1, rot);
            }
            Icon::Plus => {
                l![-0.58, 0.0; 0.58, 0.0];
                l![0.0, -0.58; 0.0, 0.58];
            }
            Icon::Minus => {
                l![-0.58, 0.0; 0.58, 0.0];
            }
            Icon::Fan => {
                dot(0.0, 0.0, 0.16);
                for k in 0..3 {
                    let base = k as f32 / 3.0 * std::f32::consts::TAU;
                    let pts: Vec<(f32, f32)> = (0..=14)
                        .map(|i| {
                            let t = i as f32 / 14.0;
                            let ang = base + t * 1.5;
                            let r = 0.22 + t * 0.66;
                            p(ang.cos() * r, ang.sin() * r)
                        })
                        .collect();
                    self.line(&pts, color, lw * 1.15);
                }
            }
            Icon::Power => {
                arc(0.74, -1.05, std::f32::consts::PI + 1.05);
                l![0.0, -0.86; 0.0, -0.05];
            }
            Icon::Auto => {
                ring(0.0, 0.0, 0.86);
                l![-0.34, 0.42; 0.0, -0.42; 0.34, 0.42];
                l![-0.2, 0.14; 0.2, 0.14];
            }
            Icon::Recirc => {
                arc(0.62, -0.4, 4.6);
                l![0.62, -0.62; 0.62, -0.2; 1.0, -0.2];
            }
            Icon::Defrost => {
                l![-0.86, 0.62; -0.56, -0.62; 0.56, -0.62; 0.86, 0.62; -0.86, 0.62];
                for x in [-0.32f32, 0.0, 0.32] {
                    l![x, 0.3; x + 0.1, 0.06; x - 0.1, -0.16];
                }
            }
            Icon::Seat => {
                l![-0.42, -0.78; -0.42, 0.12; 0.32, 0.12; 0.52, 0.78];
                l![-0.42, -0.78; -0.12, -0.78];
                l![-0.42, 0.12; 0.32, 0.12];
                l![-0.86, -0.1; -0.72, 0.0; -0.86, 0.12];
            }
            Icon::Thermo => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.14, -0.78, 0.28, 1.0, 0.14, rot);
                ring(0.0, 0.52, 0.32);
                dot(0.0, 0.52, 0.16);
                for y in [-0.5f32, -0.28] {
                    l![0.22, y; 0.52, y];
                }
            }
            Icon::Charge => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.6, -0.5, 1.2, 0.62, 0.18, rot);
                l![-0.34, -0.5; -0.34, -0.9];
                l![0.34, -0.5; 0.34, -0.9];
                l![0.0, 0.12; 0.0, 0.9];
                l![0.0, 0.9; -0.3, 0.9];
            }
            Icon::Tire => {
                ring(0.0, 0.0, 0.86);
                ring(0.0, 0.0, 0.5);
                for k in 0..5 {
                    let a = k as f32 / 5.0 * std::f32::consts::TAU;
                    l![a.cos() * 0.5, a.sin() * 0.5; a.cos() * 0.86, a.sin() * 0.86];
                }
            }
            Icon::Door => {
                self.stroke_icon_rect(cx, cy, size, color, weight, -0.62, -0.2, 1.1, 1.35, 0.16, rot);
                l![0.32, 0.1; 0.52, 0.1];
            }
            Icon::Lock => {
                self.icon_round_rect(cx, cy, size, color, 0.0, -0.05, -0.2, 1.1, 0.85, 0.16, rot);
                arc(0.36, std::f32::consts::PI, std::f32::consts::TAU);
                l![-0.36, -0.2; -0.36, -0.24];
                l![0.36, -0.2; 0.36, -0.24];
            }
            Icon::Gauge => {
                arc(0.72, std::f32::consts::PI + 0.25, std::f32::consts::TAU - 0.25);
                l![0.0, 0.3; 0.42, -0.22];
                dot(0.0, 0.3, 0.14);
            }
            Icon::Route => {
                ring(-0.55, 0.5, 0.24);
                ring(0.55, -0.5, 0.24);
                l![-0.55, 0.26; -0.55, -0.1; 0.55, 0.1; 0.55, -0.26];
            }
            Icon::Leaf => {
                arc(0.72, -2.4, 0.5);
                l![-0.5, 0.62; 0.5, -0.62];
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_icon_rect(
        &self,
        cx: f32,
        cy: f32,
        size: f32,
        color: Color32,
        weight: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        rot: f32,
    ) {
        let sr = self.icon_rect(cx, cy, size, x, y, w, h);
        let _ = rot;
        self.p.rect_stroke(
            sr,
            r * size * 0.5 * self.k,
            Stroke::new((size * 0.085 * weight).max(1.2) * self.k, color),
            StrokeKind::Inside,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_round_rect(
        &self,
        cx: f32,
        cy: f32,
        size: f32,
        color: Color32,
        _weight: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        _rot: f32,
    ) {
        let sr = self.icon_rect(cx, cy, size, x, y, w, h);
        self.p.rect_filled(sr, r * size * 0.5 * self.k, color);
    }

    fn icon_rect(&self, cx: f32, cy: f32, size: f32, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let half = size * 0.5;
        let min = self.sp(cx + x * half, cy + y * half);
        let max = self.sp(cx + (x + w) * half, cy + (y + h) * half);
        Rect::from_min_max(min, max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Nav,
    Music,
    Phone,
    Radio,
    Record,
    Bolt,
    Mic,
    Video,
    Settings,
    Sun,
    Moon,
    Calendar,
    Gallery,
    Home,
    Car,
    Apps,
    Wifi,
    Signal,
    Bluetooth,
    ChevronLeft,
    ChevronRight,
    Play,
    Pause,
    Next,
    Prev,
    Plus,
    Minus,
    Fan,
    Power,
    Auto,
    Recirc,
    Defrost,
    Seat,
    Thermo,
    Charge,
    Tire,
    Door,
    Lock,
    Gauge,
    Route,
    Leaf,
}

// ---------------------------------------------------------------------------
// Interaction helpers
// ---------------------------------------------------------------------------

/// Screen-space hit test for a design rect. Call in paint order (later wins).
pub fn hit(ui: &mut egui::Ui, cv: &Cv, r: Rect, id_src: impl std::hash::Hash + std::fmt::Debug) -> egui::Response {
    let id = ui.make_persistent_id(id_src);
    let resp = ui.interact(cv.sr(r), id, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Standard round icon button. Returns true when clicked.
pub fn icon_button(
    ui: &mut egui::Ui,
    cv: &Cv,
    r: Rect,
    id_src: impl std::hash::Hash + std::fmt::Debug + Clone,
    icon: Icon,
    active: bool,
    enabled: bool,
) -> bool {
    let resp = hit(ui, cv, r, id_src);
    let hovered = resp.hovered() && enabled;
    let pressed = resp.is_pointer_button_down_on() && enabled;
    let hn = anim_bool(cv, resp.id.with("h"), hovered, 0.12);
    let pn = anim_bool(cv, resp.id.with("p"), pressed, 0.08);
    let pal = cv.pal;
    let idle = if active { pal.accent } else { pal.chip_bg() };
    let hot = if active { mix(pal.accent, Color32::WHITE, 0.18) } else { pal.card_hi };
    let base = mix(idle, hot, hn);
    let rad = r.width().min(r.height()) * 0.5;
    let shrink = 2.2 * pn;
    if active {
        let c = r.center();
        cv.glow(c.x, c.y, rad * 2.1, with_alpha(pal.accent, 0.22 + 0.10 * hn));
    }
    cv.fill(r.shrink(shrink), rad - shrink, base);
    // 玻璃描边：未激活用细白边，激活用更亮的高光边
    let stroke_a = if active { 0.42 + 0.25 * hn } else if pal.dark { 0.16 + 0.10 * hn } else { 0.55 + 0.2 * hn };
    cv.stroke(r, rad, with_alpha(Color32::WHITE, stroke_a), 1.0);
    let col = if !enabled {
        with_alpha(pal.text3, 0.55)
    } else if active {
        Color32::WHITE
    } else {
        mix(pal.text2, pal.text, hn)
    };
    let c = r.center();
    // 悬停轻微放大、按下回弹
    let isize = r.height() * 0.46 * (1.0 + 0.07 * hn - 0.16 * pn);
    cv.icon(icon, c.x, c.y, isize, col, 1.0);
    enabled && resp.clicked()
}

/// 悬停/按下等布尔状态的平滑过渡（0..1，cubic_out，按 id 记忆状态）。
pub fn anim_bool(cv: &Cv, id: egui::Id, target: bool, time: f32) -> f32 {
    cv.ctx.animate_bool_with_time_and_easing(id, target, time, egui::emath::easing::cubic_out)
}

/// 缓出三次：用于切页/入场位移。
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// Smooth exponential approach with a rate (per second).
pub fn ease(cur: f32, target: f32, rate: f32, dt: f32) -> f32 {
    cur + (target - cur) * (1.0 - (-rate * dt).exp())
}

pub fn fmt_temp(t: f32) -> String {
    format!("{:.1}", t)
}
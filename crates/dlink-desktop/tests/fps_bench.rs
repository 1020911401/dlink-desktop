//! 动画帧率可配置（dlink.conf `anim_fps=` / DLINK_ANIM_FPS）+ 帧率实测（`[bench]`）测试。
//!
//! 纯逻辑：prefs 解析/序列化、bench 统计；交互：headless 驱动 App 跑完一轮 10s 实测。

use dlink_desktop::app::{
    bench_numbers, bench_summary, clamp_anim_fps, parse_bounds, parse_prefs, prefs_to_string, usable_rect, App,
    Bench, Opts, SourceKind, DEFAULT_ANIM_FPS, MAX_ANIM_FPS, MIN_ANIM_FPS,
};
use dlink_desktop::theme::ThemeMode;
use eframe::egui::{self, Pos2, Rect};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

struct H {
    ctx: egui::Context,
    app: App,
    t: f64,
}

impl H {
    fn new(page: usize) -> Self {
        let ctx = egui::Context::default();
        let opts = Opts {
            source: SourceKind::Mock,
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
        h.frame(1.0 / 60.0);
        h
    }

    fn frame(&mut self, gap: f64) {
        self.t += gap;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
            events: vec![],
            time: Some(self.t),
            predicted_dt: gap as f32,
            focused: true,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| {
            ui.set_min_size(egui::vec2(W, H));
            app.ui_impl(ui);
        });
        out.textures_delta.clear();
    }
}

#[test]
fn anim_fps_default_is_60_on_every_target() {
    assert_eq!(DEFAULT_ANIM_FPS, 60);
    assert_eq!(parse_prefs("").anim_fps, 60);
}

#[test]
fn parse_prefs_reads_anim_fps_and_stats() {
    let p = parse_prefs("map=2\nmusic=1\naccent=0A84FF\nanim_fps=30\nstats=1\n");
    assert_eq!(p.anim_fps, 30);
    assert!(p.stats);
    assert_eq!(p.map_idx, 2);
    assert_eq!(p.music_idx, 1);
}

#[test]
fn parse_prefs_clamps_and_ignores_garbage() {
    assert_eq!(parse_prefs("anim_fps=999").anim_fps, MAX_ANIM_FPS);
    assert_eq!(parse_prefs("anim_fps=1").anim_fps, MIN_ANIM_FPS);
    assert_eq!(parse_prefs("anim_fps=abc").anim_fps, DEFAULT_ANIM_FPS);
    let p = parse_prefs("stats=0\nnonsense\nno_equals_sign\n=5\n");
    assert!(!p.stats);
    assert_eq!(p.anim_fps, DEFAULT_ANIM_FPS);
    assert_eq!(clamp_anim_fps(60), 60);
}

#[test]
fn prefs_to_string_roundtrips() {
    let mut p = parse_prefs("map=1\nanim_fps=30\nstats=1\n");
    p.ai_base = "https://x".into();
    let s = prefs_to_string(&p, 0x0A84FF, "https://x", "m", "k");
    assert!(s.contains("anim_fps=30"));
    assert!(s.contains("stats=1"));
    let q = parse_prefs(&s);
    assert_eq!(q.anim_fps, 30);
    assert!(q.stats);
    assert_eq!(q.map_idx, 1);
}

#[test]
fn bench_numbers_synthetic_60fps_with_drops() {
    // 54 帧 16.7ms + 6 帧 40ms → 平均 ≈ 19.0ms → ≈ 52 fps；p95 = 40ms；卡顿 6 帧（>25ms）
    let mut iv = vec![16.7f32; 54];
    iv.extend(vec![40.0f32; 6]);
    let (fps, p95, drops) = bench_numbers(&iv, 60);
    assert!(fps > 45.0 && fps < 60.0, "fps={fps}");
    assert_eq!(p95, 40.0);
    assert_eq!(drops, 6);
    let line = bench_summary(&iv, &[0.5, 0.7], 60);
    assert!(line.contains("target=60fps"), "{line}");
    assert!(line.contains("drops(>1.5x budget)=6/60"), "{line}");
    assert!(bench_summary(&[], &[], 60).contains("no frames"));
    // 同一批样本按 30fps 预算（33.3ms）算 → 没有卡顿
    assert_eq!(bench_numbers(&iv, 30).2, 0);
}

#[test]
fn bench_struct_records_and_flips() {
    let mut b = Bench::new(100.0);
    assert!(b.intervals.is_empty());
    let now = std::time::Instant::now();
    // 100.0 → 触发 1 次翻页（next_flip = 100.9），并记下帧间隔
    assert_eq!(b.on_frame_start(now, 100.0), None);
    assert!(b.intervals.is_empty(), "第一帧没有前一帧，不记间隔");
    assert_eq!(b.on_frame_start(now, 101.0), Some(1));
    assert_eq!(b.intervals.len(), 1);
    assert_eq!(b.on_frame_start(now, 101.5), None);
    assert!(!b.is_done(105.0));
    assert!(b.is_done(110.0));
}

#[test]
fn toggle_anim_fps_switches_30_and_60() {
    let mut h = H::new(3);
    let a = &mut h.app;
    assert_eq!(a.prefs.anim_fps, 60);
    a.toggle_anim_fps();
    assert_eq!(a.prefs.anim_fps, 30);
    a.toggle_anim_fps();
    assert_eq!(a.prefs.anim_fps, 60);
    a.set_anim_fps(45);
    assert_eq!(a.prefs.anim_fps, 45);
    a.toggle_anim_fps();
    assert_eq!(a.prefs.anim_fps, 60, "<60 一律切回 60");
}

#[test]
fn bench_runs_ten_seconds_and_flips_pages() {
    let mut h = H::new(3);
    h.app.start_bench();
    assert!(h.app.bench.is_some());
    assert_eq!(h.app.page, 0, "start_bench 回到首页开始翻");
    let mut pages_seen = std::collections::BTreeSet::new();
    let mut frames = 0;
    while h.app.bench.is_some() && frames < 1200 {
        // 50ms 一帧（20fps 模拟，只为把 App 时钟推进到 10s）
        h.frame(1.0 / 20.0);
        pages_seen.insert(h.app.page);
        frames += 1;
    }
    assert!(h.app.bench.is_none(), "10s 后实测应结束（跑了 {frames} 帧）");
    assert!(pages_seen.len() >= 3, "应自动翻过 home/vehicle/apps 三页，实际 {pages_seen:?}");
    assert!(frames < 400, "10s / 50ms ≈ 200 帧左右结束，实际 {frames}");
}

/// 回归：启动后几帧内应把 4 个页面的底图都预烘焙好（避免首次翻页那一帧现烘 → 尖峰）。
#[test]
fn prebake_fills_all_four_pages_after_startup_frames() {
    let mut h = H::new(0);
    assert!(h.app.bg_cache_len() <= 1, "首帧只应烘当前页");
    for _ in 0..12 {
        h.frame(1.0 / 60.0);
    }
    assert_eq!(h.app.bg_cache_len(), 4, "启动数帧后 4 页底图都应已入缓存");
    // 切到任何一页都不应再触发 bake（缓存数不变）
    for p in [1usize, 2, 3, 0] {
        h.app.set_page(p);
        h.frame(1.0 / 60.0);
        assert_eq!(h.app.bg_cache_len(), 4, "翻到页 {p} 不应再触发缓存新的底图");
    }
}

/// 回归：App 时钟必须按真实帧间隔走。
/// 旧实现用 egui 的 `stable_dt`，而我们走 `request_repaint_after`（延迟重绘）→ egui 回退成
/// `predicted_dt`(1/60)，30fps 下 App 时钟只有 0.5×：一轮 10s bench 要跑 ~600 帧 / 20s。
/// 改成 `i.time` 差值后，30fps 应在 ~300 帧内结束。
#[test]
fn app_clock_follows_real_dt_at_30fps() {
    let mut h = H::new(0);
    h.app.start_bench();
    let mut frames = 0;
    while h.app.bench.is_some() && frames < 1200 {
        h.frame(1.0 / 30.0);
        frames += 1;
    }
    assert!(h.app.bench.is_none(), "30fps 下 10s 实测应结束（跑了 {frames} 帧）");
    assert!(
        (295..=310).contains(&frames),
        "30fps 下 10s ≈ 300 帧，实际 {frames}（时钟变慢说明回退到了 predicted_dt）"
    );
    // toast 计时也应按真实秒数走：2.4s 后自动消失（30fps → ~72 帧）
    h.app.toast("x");
    for _ in 0..80 {
        h.frame(1.0 / 30.0);
    }
    assert!(h.app.toast.is_none(), "30fps 下 toast 应在 2.4s 后消失");
}

/// 底部避让（BYD 原生底栏）：底部去掉 inset 设计像素，整页等比缩放上去；inset=0 原样；默认/解析也测。
#[test]
fn usable_rect_keeps_room_for_byd_bottom_bar() {
    let full = egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1920.0, 1080.0));
    assert_eq!(usable_rect(full, 0.0), full, "0 不避让");
    let r = usable_rect(full, 90.0);
    assert!((r.height() - 990.0).abs() < 0.01, "1080-90=990, got {}", r.height());
    assert_eq!(r.min, full.min);
    assert_eq!(r.max.x, full.max.x);
    // 放大到 2400x1080 屏（k=1）→ 同样抬 90
    let wide = egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(2400.0, 1080.0));
    assert!((usable_rect(wide, 90.0).height() - 990.0).abs() < 0.01);
    // 2K 屏（k=2）→ 抬 180
    let big = egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(3840.0, 2160.0));
    assert!((usable_rect(big, 90.0).height() - (2160.0 - 180.0)).abs() < 0.01);
    // 配置解析 + 序列化
    assert_eq!(parse_prefs("bottom_inset=120").bottom_inset, 120);
    assert_eq!(parse_prefs("bottom_inset=9999").bottom_inset, 300);
    let mut p = parse_prefs("bottom_inset=90");
    p.ai_base = "x".into();
    assert!(prefs_to_string(&p, 0, "x", "m", "k").contains("bottom_inset=90"));
}

/// 卡片式打开 App：`app_bounds=宽x高` 解析（非法/空 → 全屏），并随 dlink.conf 存取。
#[test]
fn app_bounds_parsing_and_prefs_roundtrip() {
    assert_eq!(parse_bounds("1200x760"), Some((1200, 760)));
    assert_eq!(parse_bounds(" 1100 X 700 "), Some((1100, 700)));
    assert_eq!(parse_bounds("1920*1080"), Some((1920, 1080)));
    assert_eq!(parse_bounds(""), None);
    assert_eq!(parse_bounds("abc"), None);
    assert_eq!(parse_bounds("100x100"), None, "太小的值拒绝（走全屏）");
    assert_eq!(parse_bounds("9999x700"), None);
    let p = parse_prefs("app_bounds=1200x760\n");
    assert_eq!(p.app_bounds, "1200x760");
    assert_eq!(parse_prefs("").app_bounds, "", "默认全屏");
    let mut q = parse_prefs("app_bounds=1200x760");
    q.ai_base = "x".into();
    assert!(prefs_to_string(&q, 0, "x", "m", "k").contains("app_bounds=1200x760"));
}

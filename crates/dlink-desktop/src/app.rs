//! Application state + the eframe update loop.

use crate::chrome;
use crate::{acpanel, ai, apps, home, launcher, settings, vehicle};
use crate::theme::{self, Cv, Palette, ThemeMode};
use dlink_signals::{ControlCommand, VehicleSource, VehicleState};
use eframe::egui::{self, Color32, Key, Pos2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub svc: String,
    pub pos: f32,
    pub dur: f32,
    pub playing: bool,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            title: "一路向北".into(),
            artist: "周杰伦".into(),
            album: "十一月的萧邦".into(),
            svc: "蓝牙音乐".into(),
            pos: 78.0,
            dur: 269.0,
            playing: true,
        }
    }
}

impl MediaState {
    pub fn next(&mut self) {
        let lib = [
            ("一路向北", "周杰伦", "十一月的萧邦", 269.0),
            ("夜曲", "周杰伦", "十一月的萧邦", 226.0),
            ("晴天", "周杰伦", "叶惠美", 269.0),
            ("稻香", "周杰伦", "魔杰座", 223.0),
        ];
        let idx = lib
            .iter()
            .position(|(t, _, _, _)| *t == self.title)
            .map(|i| (i + 1) % lib.len())
            .unwrap_or(0);
        let (t, a, al, d) = lib[idx];
        self.title = t.into();
        self.artist = a.into();
        self.album = al.into();
        self.dur = d;
        self.pos = 0.0;
    }
    pub fn prev(&mut self) {
        if self.pos > 5.0 {
            self.pos = 0.0;
        } else {
            self.next();
        }
    }
    pub fn fmt_pos(&self) -> (String, String) {
        let f = |s: f32| format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32);
        // 真实媒体（bridge）拿不到总时长：右边显示 --:--
        (f(self.pos), if self.dur > 0.0 { f(self.dur) } else { "--:--".to_string() })
    }
}

pub struct NavState {
    pub eta_min: u32,
    pub dist_km: f32,
    pub dest: String,
    pub road: String,
    pub progress: f32,
}

impl Default for NavState {
    fn default() -> Self {
        Self {
            eta_min: 24,
            dist_km: 9.8,
            dest: "景洪市人民医院".into(),
            road: "宣慰大道".into(),
            progress: 0.42,
        }
    }
}

pub struct ShotCfg {
    pub path: String,
    pub wait_frames: u32,
    pub requested: bool,
    /// true = 截图后直接退出（CLI --shot）；false = 交互式按 S，截图后弹 toast 继续运行
    pub exit_after: bool,
    pub done: Arc<AtomicBool>,
    pub error: Arc<AtomicBool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SourceKind {
    Mock,
    /// 车机本机：直接执行 `service call autoservice ...`（需 shell 身份或车机放行）。
    OnDevice { protocol: Option<dlink_signals::byd::Protocol> },
    /// PC 经 `adb [-s serial] shell service call ...` 读取。
    Adb { serial: Option<String>, protocol: Option<dlink_signals::byd::Protocol> },
    /// 连车机上 shell 身份运行的 `dlink-bridge`（TCP 127.0.0.1:45678）。车机 APK 的默认源。
    Bridge { addr: Option<String> },
}

/// 按配置构建数据源。
pub fn build_source(kind: &SourceKind, sim_seconds: f32) -> Box<dyn VehicleSource> {
    use dlink_signals::byd::{AdbSource, Shell};
    match kind {
        SourceKind::Mock => {
            let mut m = dlink_signals::mock::MockSource::new();
            if sim_seconds > 0.0 {
                m.advance(sim_seconds);
            }
            Box::new(m)
        }
        SourceKind::OnDevice { protocol } => {
            let mut a = AdbSource::new(Shell::local(), *protocol);
            a.label = "车机".into();
            Box::new(a)
        }
        SourceKind::Adb { serial, protocol } => {
            Box::new(AdbSource::new(Shell::adb(serial.as_deref()), *protocol))
        }
        SourceKind::Bridge { addr } => Box::new(dlink_signals::byd::BridgeSource::new(
            addr.as_deref().unwrap_or(dlink_signals::byd::BRIDGE_ADDR),
        )),
    }
}

pub struct Opts {
    pub source: SourceKind,
    pub page: usize,
    pub theme: ThemeMode,
    pub clock: Option<(u32, u32)>,
    pub shot: Option<(String, u32)>,
    pub sim_seconds: f32,
    pub size: (f32, f32),
    pub max_seconds: Option<f32>,
    pub fullscreen: bool,
}

pub struct App {
    pub page: usize,
    pub page_t: f32,
    pub t: f32,
    pub dt: f32,
    pub frame: u32,
    pub src: Box<dyn VehicleSource>,
    pub v: VehicleState,
    pub disp_soc: f32,
    pub disp_range: f32,
    /// 平滑显示的车速（状态栏 / 车辆页一致）
    pub disp_speed: f32,
    /// 翻页方向：+1 下一屏（新页从右侧滑入）、-1 上一屏
    page_dir: f32,
    pub media: MediaState,
    /// 媒体数据来自车机（bridge 抓到真实播放信息）→ 控制按钮走 bridge `media …`，不再动演示库
    pub media_real: bool,
    pub nav: NavState,
    pub theme_mode: ThemeMode,
    pub pal: Palette,
    pub toast: Option<(String, f32)>,
    pub clock_override: Option<(u32, u32)>,
    pub fan_angle: f32,
    pub shot: Option<ShotCfg>,
    pub now_hms: (u32, u32, u32),
    pub weekday: u32,
    pub date_md: (u32, u32),
    pub source_label: String,
    pub max_seconds: Option<f32>,
    pub apps_opened: Option<(String, f32)>,
    /// 运行中可切回的车机数据源配置（None = 当前就是实时源或本就来自 mock 参数）。
    pub live_cfg: Option<SourceKind>,
    // ---- 性能（22 款车机 GPU/CPU 弱）：背景烘焙贴图 + 智能重绘 ----
    /// 整页烘焙底图缓存（按 key 找，最多留 4 张 → 翻回已看过的页不用重新烘焙）
    bg: Vec<(BgKey, egui::TextureHandle)>,
    /// 无卡片的小号底图（切页滑入动画用，只依赖主题+尺寸）
    bg_plain: Option<(PlainKey, egui::TextureHandle)>,
    /// 待预烘焙的其它页（换主题/换尺寸/换强调色后重新排队；每帧最多烘一页）
    prebake: Vec<usize>,
    /// 预烘焙队列对应的 (dark, pw, ph, accent)
    prebake_key: Option<(bool, u32, u32, u32)>,
    anim_until: f32,
    start: std::time::Instant,
    pub stats: bool,
    stat_frames: u32,
    pub stat_t0: std::time::Instant,
    stat_cpu: f64,
    /// 帧率实测进行中（Some）时的累计状态；结束打 `[bench]` 日志后清空
    pub bench: Option<Bench>,
    /// 触摸/鼠标滑动起页：按下时的屏幕坐标
    swipe_start: Option<egui::Pos2>,
    /// 空调面板（零层级弹层）是否打开、打开了多久
    pub ac_panel: bool,
    pub ac_t: f32,
    /// 默认应用选择（地图/音乐候选下标，持久化在应用私有目录 dlink.conf）
    pub prefs: Prefs,
    /// 车机上真正能选的地图 / 音乐应用（启动时动态枚举 → 装了什么就有什么；PC 预览 = 固定候选表）
    pub maps: Vec<(String, String)>,
    pub musics: Vec<(String, String)>,
    /// 打开后备箱的二次确认弹窗（Some(elapsed 秒) 表示开着）
    pub trunk_confirm: Option<f32>,
    /// 首页大卡样式：false = 地图壁纸，true = 车模壁纸（车身/车门状态）
    pub home_car: bool,
    /// 基础强调色（按钮 / 激活页 / 进度条 / 环境光 都由它派生）
    pub accent: Color32,
    /// 自定义强调色弹层是否打开
    pub accent_dialog: bool,
    /// AI 指令助手面板
    pub ai: ai::AiUi,
    /// 检查更新状态
    pub upd: crate::update::UpdateUi,
    /// 应用内直连车机（service call）状态
    pub link: crate::link::LinkUi,
    /// 本应用当前是不是默认主屏幕（None = 未知 / PC）
    pub home_default: Option<bool>,
    /// 三指手势跟踪（活动触点、三指中心起点/最后位置、本轮是否出现过三指）
    touches: std::collections::BTreeMap<u64, egui::Pos2>,
    tf_start: Option<egui::Pos2>,
    tf_last: Option<egui::Pos2>,
    multi_touch_seen: bool,
    /// 进程启动时刻（打印冷启动耗时用）
    init_start: std::time::Instant,
    /// 上一帧的 egui 时间轴（秒），用于算真实帧间隔（替代不可靠的 `stable_dt`）
    last_time: f64,
    first_frame_logged: bool,
}

/// 默认应用选择（地图/音乐）+ AI 助手配置 + 动画帧率
#[derive(Clone, Debug)]
pub struct Prefs {
    pub map_idx: usize,
    pub music_idx: usize,
    /// AI 助手配置（OpenAI 兼容接口；key 只在车机本机 dlink.conf）
    pub ai_base: String,
    pub ai_model: String,
    pub ai_key: String,
    /// 动画帧率上限（30/60，dlink.conf 的 `anim_fps=`，环境变量 DLINK_ANIM_FPS 可覆盖）
    pub anim_fps: u64,
    /// 打开性能统计日志（dlink.conf 的 `stats=1`；车机上没法给 app 进程塞环境变量）
    pub stats: bool,
    /// 底部避让（设计像素）：BYD 原生底栏（返回/主页/多任务/相机…）是系统窗口、盖在 Dock 上面，
    /// 把整页等比缩到 `1080 - bottom_inset` 里，Dock 就抬到系统栏之上。车机默认 90，PC 0。
    pub bottom_inset: u32,
    /// 卡片式打开 App：`宽x高`（真实像素，如 `1200x760`）；空 = 全屏。
    /// 走 `ActivityOptions.setLaunchBounds`，只有车机 ROM 开了 freeform/多窗口才生效（不支持就仍全屏）。
    pub app_bounds: String,
}

/// 车机默认底部避让 90 设计像素（按 1080 高算 ≈ 8%），PC 0
pub fn default_bottom_inset() -> u32 {
    if cfg!(target_os = "android") { 90 } else { 0 }
}

impl Default for Prefs {
    fn default() -> Self {
        let a = ai::AiConfig::default();
        Self {
            map_idx: 0,
            music_idx: 0,
            ai_base: a.base_url,
            ai_model: a.model,
            ai_key: a.api_key,
            anim_fps: DEFAULT_ANIM_FPS,
            stats: false,
            bottom_inset: default_bottom_inset(),
            app_bounds: String::new(),
        }
    }
}

/// 车机端持久化路径（应用私有目录，app uid 可写）
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const PREFS_PATH: &str = "/data/user/0/com.dlink.desktop/files/dlink.conf";

/// 解析 dlink.conf 的一行（`key=value`）；纯函数，PC 上可单测。
fn apply_pref_line(p: &mut Prefs, line: &str) {
    if let Some((k, v)) = line.split_once('=') {
        let idx = v.trim().parse::<usize>().unwrap_or(0);
        match k.trim() {
            "map" => p.map_idx = idx.min(launcher::MAP_CANDIDATES.len().saturating_sub(1)),
            "music" => p.music_idx = idx.min(launcher::MUSIC_CANDIDATES.len().saturating_sub(1)),
            "ai_base" if !v.trim().is_empty() => p.ai_base = v.trim().to_string(),
            "ai_model" if !v.trim().is_empty() => p.ai_model = v.trim().to_string(),
            "ai_key" => p.ai_key = v.trim().to_string(),
            "anim_fps" => {
                if let Ok(f) = v.trim().parse::<u64>() {
                    p.anim_fps = clamp_anim_fps(f);
                }
            }
            "stats" => p.stats = matches!(v.trim(), "1" | "true" | "on" | "yes"),
            "bottom_inset" => {
                if let Ok(n) = v.trim().parse::<u32>() {
                    p.bottom_inset = n.min(300);
                }
            }
            "app_bounds" => p.app_bounds = v.trim().to_string(),
            _ => {}
        }
    }
}

/// 解析整份 dlink.conf（未知行忽略，缺省值来自 `Prefs::default`）。
pub fn parse_prefs(text: &str) -> Prefs {
    let mut p = Prefs::default();
    for line in text.lines() {
        apply_pref_line(&mut p, line);
    }
    p
}

/// 序列化 dlink.conf（save_prefs 用；纯函数便于测试）。
pub fn prefs_to_string(p: &Prefs, accent_rgb: u32, ai_base: &str, ai_model: &str, ai_key: &str) -> String {
    format!(
        "map={}\nmusic={}\naccent={:06X}\nai_base={}\nai_model={}\nai_key={}\nanim_fps={}\nstats={}\nbottom_inset={}\napp_bounds={}\n",
        p.map_idx,
        p.music_idx,
        accent_rgb,
        ai_base.trim(),
        ai_model.trim(),
        ai_key.trim(),
        p.anim_fps,
        if p.stats { 1 } else { 0 },
        p.bottom_inset,
        p.app_bounds.trim()
    )
}

fn load_prefs() -> Prefs {
    let mut p = Prefs::default();
    let _ = &mut p; // 非 Android 构建不读文件，避免 unused_mut 警告
    #[cfg(target_os = "android")]
    if let Ok(s) = std::fs::read_to_string(PREFS_PATH) {
        p = parse_prefs(&s);
    }
    // 车机上调参覆盖文件（adb shell 就能写，app 只要读）：每行 key=value，覆盖 dlink.conf
    //   adb shell "echo bottom_inset=120 > /data/local/tmp/dlink_ui.conf"
    //   adb shell "echo app_bounds=1200x760 >> /data/local/tmp/dlink_ui.conf"
    #[cfg(target_os = "android")]
    if let Ok(s) = std::fs::read_to_string("/data/local/tmp/dlink_ui.conf") {
        for line in s.lines() {
            apply_pref_line(&mut p, line);
        }
    }
    // 环境变量覆盖（PC 联调 / 车机上临时 A/B：adb shell setprop 不行，得用 conf 或重装带 env 的启动）
    if let Ok(f) = std::env::var("DLINK_ANIM_FPS") {
        if let Ok(n) = f.trim().parse::<u64>() {
            p.anim_fps = clamp_anim_fps(n);
        }
    }
    if let Ok(s) = std::env::var("DLINK_STATS") {
        if matches!(s.trim(), "1" | "true" | "on" | "yes") {
            p.stats = true;
        }
    }
    if let Ok(s) = std::env::var("DLINK_BOTTOM_INSET") {
        if let Ok(n) = s.trim().parse::<u32>() {
            p.bottom_inset = n.min(300);
        }
    }
    if let Ok(s) = std::env::var("DLINK_APP_BOUNDS") {
        p.app_bounds = s.trim().to_string();
    }
    // PC 联调：DLINK_AI_KEY / DLINK_AI_BASE / DLINK_AI_MODEL 覆盖配置（不用把 key 写进文件）
    if let Ok(k) = std::env::var("DLINK_AI_KEY") {
        if !k.trim().is_empty() {
            p.ai_key = k.trim().to_string();
        }
    }
    if let Ok(b) = std::env::var("DLINK_AI_BASE") {
        if !b.trim().is_empty() {
            p.ai_base = b.trim().to_string();
        }
    }
    if let Ok(m) = std::env::var("DLINK_AI_MODEL") {
        if !m.trim().is_empty() {
            p.ai_model = m.trim().to_string();
        }
    }
    p
}

/// (dark, 页面, 屏宽 px, 屏高 px, 强调色)
type BgKey = (bool, usize, u32, u32, u32);
/// (dark, 屏宽 px, 屏高 px, 强调色)
type PlainKey = (bool, u32, u32, u32);

fn accent_rgb(c: egui::Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

fn load_prefs_accent() -> egui::Color32 {
    let mut rgb = 0x0A84FFu32;
    let _ = &mut rgb; // 同上：非 Android 构建不读文件
    #[cfg(target_os = "android")]
    if let Ok(s) = std::fs::read_to_string(PREFS_PATH) {
        for line in s.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "accent" {
                    if let Ok(x) = u32::from_str_radix(v.trim().trim_start_matches('#'), 16) {
                        rgb = x & 0xFFFFFF;
                    }
                }
            }
        }
    }
    egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// 动画帧率上限默认值：30/60 可在 dlink.conf（`anim_fps=`）或 DLINK_ANIM_FPS 里改；
/// 默认车机（Android）与 PC 都跑 **60fps** 上限（旧版车机写死 30fps，比迪友系统的 60Hz 动画观感差）。
/// 空闲时一律降到 1Hz（时钟/数据轮询足够）。
pub const DEFAULT_ANIM_FPS: u64 = 60;
pub const MIN_ANIM_FPS: u64 = 15;
pub const MAX_ANIM_FPS: u64 = 120;
pub const IDLE_MS: u64 = 1000;

pub fn clamp_anim_fps(v: u64) -> u64 {
    v.clamp(MIN_ANIM_FPS, MAX_ANIM_FPS)
}

/// 解析卡片尺寸 `宽x高`（真实像素，如 `1200x760`）；非法/空 → None（= 全屏打开）
pub fn parse_bounds(s: &str) -> Option<(i32, i32)> {
    let t = s.trim().to_ascii_lowercase().replace('X', "x").replace("*", "x");
    let (w, h) = t.split_once('x')?;
    let w: i32 = w.trim().parse().ok()?;
    let h: i32 = h.trim().parse().ok()?;
    if (320..=4096).contains(&w) && (240..=4096).contains(&h) {
        Some((w, h))
    } else {
        None
    }
}

/// 整页可用区域：`full` 底部去掉 `inset_design` 条（设计像素，按 1080 高的缩放比例换算）。
/// BYD 原生底栏盖在 Dock 上时用它把整页抬到系统栏上面；PC/无避让时原样返回。
pub fn usable_rect(full: egui::Rect, inset_design: f32) -> egui::Rect {
    if inset_design <= 0.0 || full.height() <= 1.0 {
        return full;
    }
    let k = (full.height() / 1080.0).min(full.width() / 1920.0);
    let inset = inset_design * k;
    egui::Rect::from_min_max(full.min, egui::pos2(full.max.x, (full.max.y - inset).max(full.min.y + 1.0)))
}

/// 帧率实测时长（秒）
pub const BENCH_SECS: f32 = 10.0;
/// 实测时每页停留（秒）：0.9s 一翻，覆盖滑入动画 + 静止几帧
pub const BENCH_FLIP_SECS: f32 = 0.9;

/// 帧率实测状态：记录每帧起点间隔（ms）与本帧 update 耗时（ms），结束时出 p50/p95/max。
pub struct Bench {
    pub t0: std::time::Instant,
    last_frame: Option<std::time::Instant>,
    /// 每帧间隔（ms，从上一帧起点到本帧起点）
    pub intervals: Vec<f32>,
    /// 每帧 update 耗时（ms）
    pub updates: Vec<f32>,
    next_flip: f32,
    next_page: usize,
    started_t: f32,
}

impl Bench {
    pub fn new(now: f32) -> Self {
        Self {
            t0: std::time::Instant::now(),
            last_frame: None,
            intervals: Vec::new(),
            updates: Vec::new(),
            next_flip: now + BENCH_FLIP_SECS,
            next_page: 1,
            started_t: now,
        }
    }

    /// 记一帧的起点时间（返回这帧是否要翻页：`Some(page)`）
    pub fn on_frame_start(&mut self, now_instant: std::time::Instant, now_t: f32) -> Option<usize> {
        if let Some(prev) = self.last_frame {
            self.intervals.push((now_instant - prev).as_secs_f32() * 1000.0);
        }
        self.last_frame = Some(now_instant);
        if now_t >= self.next_flip {
            let p = self.next_page;
            self.next_page = (p + 1) % 3;
            self.next_flip = now_t + BENCH_FLIP_SECS;
            Some(p)
        } else {
            None
        }
    }

    /// 本帧 update 结束：记耗时
    pub fn on_frame_end(&mut self, frame_t0: std::time::Instant) {
        self.updates.push(frame_t0.elapsed().as_secs_f32() * 1000.0);
    }

    /// 到点没有（按 App 自己的时钟算，headless 测试可用合成 dt 跑完）
    pub fn is_done(&self, now_t: f32) -> bool {
        now_t - self.started_t >= BENCH_SECS
    }
}

/// 实测样本的核心数字：(fps, 帧间隔 p95 ms, 卡顿帧数)
pub fn bench_numbers(intervals: &[f32], target_fps: u64) -> (f32, f32, usize) {
    if intervals.is_empty() {
        return (0.0, 0.0, 0);
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg = sorted.iter().sum::<f32>() / sorted.len() as f32;
    let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
    let i95 = (((sorted.len() - 1) as f32) * 0.95).round() as usize;
    let p95 = sorted[i95.min(sorted.len() - 1)];
    let budget = 1000.0 / target_fps.max(1) as f32;
    let drops = sorted.iter().filter(|i| **i > budget * 1.5).count();
    (fps, p95, drops)
}

/// 把实测样本算成一行结论（纯函数，便于单测）。
pub fn bench_summary(intervals: &[f32], updates: &[f32], target_fps: u64) -> String {
    if intervals.is_empty() {
        return "[bench] no frames".to_string();
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pick = |p: f32| -> f32 {
        let i = ((sorted.len() - 1) as f32 * p).round() as usize;
        sorted[i.min(sorted.len() - 1)]
    };
    let avg: f32 = sorted.iter().sum::<f32>() / sorted.len() as f32;
    let (fps, p95, drops) = bench_numbers(intervals, target_fps);
    // 最大值出现在第几帧（bench 内帧序号，翻页发生在每 ~0.9s 处 → 30fps≈每 27 帧、60fps≈每 54 帧）
    let worst_i = intervals
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let worst_u = updates
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let (uavg, umax) = if updates.is_empty() {
        (0.0, 0.0)
    } else {
        (
            updates.iter().sum::<f32>() / updates.len() as f32,
            updates.iter().cloned().fold(0.0f32, f32::max),
        )
    };
    format!(
        "[bench] target={}fps frames={} fps={:.1} interval avg={:.1} p50={:.1} p95={:.1} max={:.1}@f{} ms | update avg={:.2} max={:.2}@f{} ms | drops(>1.5x budget)={}/{}",
        target_fps,
        sorted.len(),
        fps,
        avg,
        pick(0.50),
        p95,
        sorted[sorted.len() - 1],
        worst_i,
        uavg,
        umax,
        worst_u,
        drops,
        sorted.len()
    )
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Opts) -> Self {
        // 车机 GLES 探针：启动就把实际拿到的 GL 版本/渲染器写日志（`adb logcat | grep "\[dlink\] GL"`）。
        // egui_glow 会按 SHADING_LANGUAGE_VERSION 自适应 `#version 100`(GLES2) / `#version 300 es`(GLES3)，
        // eframe 自己也有 OpenGL3.3 → GLES2 → 兼容模式 三级上下文回退，所以这里只记录、不改渲染路径。
        if let Some(gl) = &cc.gl {
            use eframe::glow::HasContext as _;
            let (ver, rend, vend, sl) = unsafe {
                (
                    gl.get_parameter_string(eframe::glow::VERSION),
                    gl.get_parameter_string(eframe::glow::RENDERER),
                    gl.get_parameter_string(eframe::glow::VENDOR),
                    gl.get_parameter_string(eframe::glow::SHADING_LANGUAGE_VERSION),
                )
            };
            eprintln!("[dlink] GL version={ver} | renderer={rend} | vendor={vend} | sl={sl}");
        }
        Self::new_with_ctx(&cc.egui_ctx, opts)
    }

    /// 用任意 `egui::Context` 构建（headless 逻辑测试不经过 eframe）。
    pub fn new_with_ctx(ctx: &egui::Context, opts: Opts) -> Self {
        let init_start = std::time::Instant::now();
        let font_info = theme::install_fonts(ctx);
        eprintln!("[dlink] fonts: {font_info}");
        ctx.set_visuals(egui::Visuals::dark());
        // 单 pass：本 UI 全部自绘，不需要 egui 的二遍布局（车机上少跑一整轮）
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(1).unwrap());
        let mut src: Box<dyn VehicleSource> = build_source(&opts.source, opts.sim_seconds);
        // 以 mock 启动时也保留一个实时源配置，设置页的「车机信号」按钮才可用
        let live_cfg = match &opts.source {
            SourceKind::Mock => Some(SourceKind::Bridge { addr: None }),
            other => Some(other.clone()),
        };
        let v = src.poll(0.016);
        let source_label = src.source_name();
        let now = chrono::Local::now();
        use chrono::{Datelike, Timelike};
        let (now_hms, weekday, date_md) = if let Some((h, m)) = opts.clock {
            ((h, m, 0), now.weekday().number_from_monday(), (now.month(), now.day()))
        } else {
            (
                (now.hour(), now.minute(), now.second()),
                now.weekday().number_from_monday(),
                (now.month(), now.day()),
            )
        };
        let night = is_night(now_hms.0);
        let pal = theme::resolve_palette(opts.theme, night);
        let shot = opts.shot.map(|(path, wait_frames)| ShotCfg {
            path,
            wait_frames: wait_frames.max(2),
            requested: false,
            exit_after: true,
            done: Arc::new(AtomicBool::new(false)),
            error: Arc::new(AtomicBool::new(false)),
        });
        let prefs = load_prefs();
        let mut ai_ui = ai::AiUi::default();
        ai_ui.cfg.base_url = prefs.ai_base.clone();
        ai_ui.cfg.model = prefs.ai_model.clone();
        ai_ui.cfg.api_key = prefs.ai_key.clone();
        // DLINK_DEMO_AI=1：启动即展开 AI 助手面板（截图/调试）
        ai_ui.open = std::env::var("DLINK_DEMO_AI").is_ok();
        ai_ui.cfg_open = std::env::var("DLINK_DEMO_AI_CFG").is_ok();
        let mut link_ui = crate::link::LinkUi::default();
        // DLINK_DEMO_GUIDE=1：启动即展开权限引导弹层（截图/调试）
        link_ui.guide_open = std::env::var("DLINK_DEMO_GUIDE").is_ok();
        if link_ui.guide_open {
            link_ui.adb = Some(launcher::adb_enabled());
            link_ui.wifi_adb = Some(launcher::wireless_adb_enabled());
        }
        Self {
            page: opts.page.min(3),
            page_t: 5.0,
            t: 0.0,
            dt: 0.016,
            frame: 0,
            disp_soc: v.soc,
            disp_range: v.range_km,
            disp_speed: v.speed_kmh,
            page_dir: 1.0,
            v,
            src,
            media: MediaState::default(),
            media_real: false,
            nav: NavState::default(),
            theme_mode: opts.theme,
            pal,
            toast: None,
            clock_override: opts.clock,
            fan_angle: 0.0,
            shot,
            now_hms,
            weekday,
            date_md,
            source_label,
            max_seconds: opts.max_seconds,
            apps_opened: None,
            live_cfg,
            bg: Vec::new(),
            bg_plain: None,
            prebake: Vec::new(),
            prebake_key: None,
            anim_until: 2.5,
            start: std::time::Instant::now(),
            stats: std::env::var("DLINK_STATS").is_ok() || prefs.stats,
            stat_frames: 0,
            stat_t0: std::time::Instant::now(),
            stat_cpu: 0.0,
            bench: None,
            swipe_start: None,
            // DLINK_DEMO_PANEL=1：启动就展开空调面板（截图/调试用）
            ac_panel: std::env::var("DLINK_DEMO_PANEL").is_ok(),
            ac_t: 1.0,
            prefs,
            ai: ai_ui,
            upd: Default::default(),
            link: link_ui,
            home_default: launcher::is_default_home(),
            maps: launcher::map_candidates(),
            musics: launcher::music_candidates(),
            trunk_confirm: None,
            home_car: std::env::var("DLINK_DEMO_CAR").is_ok(),
            accent: std::env::var("DLINK_ACCENT")
                .ok()
                .and_then(|h| u32::from_str_radix(h.trim_start_matches('#'), 16).ok())
                .map(|x| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8))
                .unwrap_or_else(load_prefs_accent),
            accent_dialog: std::env::var("DLINK_DEMO_ACCENT").is_ok(),
            touches: std::collections::BTreeMap::new(),
            tf_start: None,
            tf_last: None,
            multi_touch_seen: false,
            init_start,
            last_time: 0.0,
            first_frame_logged: false,
        }
    }

    /// 切换到演示模拟数据（车机上读取不到信号时也能演示界面）。
    pub fn set_mock_source(&mut self) {
        if self.read_only_source() && self.source_label.starts_with("模拟") {
            return;
        }
        if self.live_cfg.is_none() {
            self.live_cfg = Some(SourceKind::OnDevice { protocol: None });
        }
        self.src = build_source(&SourceKind::Mock, 0.0);
        self.v = self.src.poll(0.016);
        self.source_label = self.src.source_name();
        self.disp_soc = self.v.soc;
        self.disp_range = self.v.range_km;
        self.apps_opened = None;
        self.toast("已切换为演示模拟数据");
    }

    /// 切回车机实时数据源。
    pub fn set_live_source(&mut self) {
        let Some(cfg) = self.live_cfg.clone() else {
            self.toast("没有可用的车机数据源配置（请用 --source 启动）");
            return;
        };
        self.src = build_source(&cfg, 0.0);
        self.v = self.src.poll(0.016);
        self.source_label = self.src.source_name();
        self.disp_soc = self.v.soc;
        self.disp_range = self.v.range_km;
        self.apps_opened = None;
        self.toast(format!("正在读取 {} 信号 …", self.source_label));
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), 0.0));
    }

    /// 下发车控指令；只读数据源返回 false（并提示），调用方据此决定要不要弹“成功”toast。
    /// 媒体控制：真实源（bridge 抓到车机媒体）→ 经 TCP 让 bridge 执行 `input keyevent`；
    /// 否则操作内置演示歌单（不动真车）。
    pub fn media_control(&mut self, cmd: &str) {
        if self.media_real && Self::bridge_media_cmd(cmd) {
            return;
        }
        match cmd {
            "next" => self.media.next(),
            "prev" => self.media.prev(),
            _ => self.media.playing = !self.media.playing,
        }
    }

    /// 给 bridge 发一行 `media <cmd>`（127.0.0.1:45678），收到 `ok` 才算成功
    fn bridge_media_cmd(cmd: &str) -> bool {
        use std::io::{Read, Write};
        let Ok(addr) = "127.0.0.1:45678".parse() else { return false };
        let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(250)) else {
            return false;
        };
        let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(600)));
        if s.write_all(format!("media {cmd}\n").as_bytes()).is_err() {
            return false;
        }
        let mut buf = [0u8; 8];
        matches!(s.read(&mut buf), Ok(n) if n >= 2 && &buf[..2] == b"ok")
    }

    pub fn cmd(&mut self, c: ControlCommand) -> bool {
        if self.read_only_source() {
            self.toast("只读数据源 · 车控指令未下发");
            return false;
        }
        self.src.control(c);
        // Re-poll immediately so the UI reflects the change in the same frame.
        let v = self.src.poll(0.0);
        self.v = v;
        true
    }

    pub fn read_only_source(&self) -> bool {
        !self.src.source_name().starts_with("模拟")
    }

    pub fn set_page(&mut self, p: usize) {
        let p = p.min(3);
        self.ac_panel = false;
        self.trunk_confirm = None;
        if p == 3 {
            // 进设置页时刷新「是否默认桌面」（JNI 一次，很轻）
            self.home_default = launcher::is_default_home();
        }
        if self.page != p {
            self.page_dir = if p > self.page { 1.0 } else { -1.0 };
            self.page = p;
            self.page_t = 0.0;
            self.anim_until = self.t + 0.6;
        }
    }

    pub fn is_night(&self) -> bool {
        is_night(self.now_hms.0)
    }

    /// 已缓存的整页底图张数（预烘焙诊断/测试用）
    pub fn bg_cache_len(&self) -> usize {
        self.bg.len()
    }

    /// 烘焙一页的静态底图并放进 `bg` 缓存（最多 4 张）；已有同 key 则跳过。
    fn bake_and_cache(
        &mut self,
        ctx: &egui::Context,
        pal: &Palette,
        page: usize,
        pw: u32,
        ph: u32,
        sw: f32,
        sh: f32,
    ) {
        let key: BgKey = (pal.dark, page, pw, ph, accent_rgb(self.accent));
        if self.bg.iter().any(|(k, _)| *k == key) {
            return;
        }
        let cards = theme::page_cards(page, pal);
        let tw = pw.min(2560) as usize;
        let th = ((ph as f32) * (tw as f32 / pw.max(1) as f32)).round().max(1.0) as usize;
        let t0 = std::time::Instant::now();
        let img = theme::bake_scene(pal, tw, th, sw, sh, &cards);
        if self.stats {
            eprintln!(
                "[stats] bake page {} {}x{} in {:.1} ms",
                page,
                tw,
                th,
                t0.elapsed().as_secs_f32() * 1000.0
            );
        }
        let tex = ctx.load_texture("dl_bg", img, egui::TextureOptions::LINEAR);
        if self.bg.len() >= 4 {
            let _ = self.bg.remove(0);
        }
        self.bg.push((key, tex));
    }

    pub fn save_prefs(&self) {
        #[cfg(target_os = "android")]
        {
            if let Some(dir) = std::path::Path::new(PREFS_PATH).parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(
                PREFS_PATH,
                prefs_to_string(
                    &self.prefs,
                    accent_rgb(self.accent),
                    &self.ai.cfg.base_url,
                    &self.ai.cfg.model,
                    &self.ai.cfg.api_key,
                ),
            );
        }
    }

    /// 设定动画帧率上限（30/60/…，clamp 到 15–120），落盘 dlink.conf
    pub fn set_anim_fps(&mut self, fps: u64) {
        self.prefs.anim_fps = clamp_anim_fps(fps);
        self.save_prefs();
        self.anim_until = self.t + 0.6;
    }

    /// 设置页按钮：30 ↔ 60 切换
    pub fn toggle_anim_fps(&mut self) {
        let next = if self.prefs.anim_fps >= 60 { 30 } else { 60 };
        self.set_anim_fps(next);
    }

    /// 开始帧率实测：10 秒自动翻页，结束时打 `[bench]` 日志 + toast
    pub fn start_bench(&mut self) {
        self.set_page(0);
        self.bench = Some(Bench::new(self.t));
        self.anim_until = self.t + 1.0;
        self.toast("开始测帧率：10 秒自动翻页，结果写入 logcat");
    }

    /// 保存强调色到 dlink.conf（Android），PC 上仅内存生效
    pub fn save_accent(&mut self) {
        self.save_prefs();
    }

    /// 「设为默认桌面」：app 不能自己设，只能打开系统「默认应用 → 主屏幕」选择页
    pub fn set_default_home(&mut self) {
        let ok = launcher::open_home_settings();
        self.toast(if ok { "已打开系统主屏幕设置：选「DiLink桌面」并点始终" } else { "PC 预览：车机上会打开默认桌面设置页" });
    }

    /// 「取消默认桌面」：先清本应用的 HOME 偏好，再打开系统选择页让用户挑别的桌面
    pub fn clear_default_home(&mut self) {
        let cleared = launcher::clear_home_default();
        let opened = launcher::open_home_settings();
        self.home_default = launcher::is_default_home();
        if cleared {
            self.toast(if opened { "已取消默认桌面，请在列表里改选其他桌面" } else { "已取消默认桌面" });
        } else if opened {
            self.toast("已打开主屏幕设置：改选其他桌面即可取消");
        } else {
            self.toast("PC 预览：车机上会清除默认桌面并打开选择页");
        }
    }

    pub fn map_choice(&self) -> (String, String) {
        let n = self.maps.len().max(1);
        self.maps[self.prefs.map_idx % n].clone()
    }

    pub fn music_choice(&self) -> (String, String) {
        let n = self.musics.len().max(1);
        self.musics[self.prefs.music_idx % n].clone()
    }

    /// 在「已安装」的候选里切到下一个默认地图（候选 = 启动时从车机枚举出来的，装了什么就有什么）
    pub fn cycle_map(&mut self) {
        let n = self.maps.len();
        if n == 0 {
            self.toast("没找到可用的地图应用");
            return;
        }
        self.prefs.map_idx = (self.prefs.map_idx + 1) % n;
        self.save_prefs();
        let name = self.maps[self.prefs.map_idx].0.clone();
        self.toast(format!("默认地图：{name}"));
    }

    /// 同上：在枚举到的音乐应用里切到下一个
    pub fn cycle_music(&mut self) {
        let n = self.musics.len();
        if n == 0 {
            self.toast("没找到可用的音乐应用");
            return;
        }
        self.prefs.music_idx = (self.prefs.music_idx + 1) % n;
        self.save_prefs();
        let name = self.musics[self.prefs.music_idx].0.clone();
        self.toast(format!("默认音乐：{name}"));
    }

    /// 打开默认地图（高德车机版等）；PC 预览只弹提示
    /// 启动 App：配置了 `app_bounds=宽x高` 就试卡片窗口（ActivityOptions.setLaunchBounds，居中），
    /// 否则全屏；ROM 不支持 freeform 时系统忽略 bounds（仍全屏打开，不报错）。
    fn launch_pkg(&self, pkg: &str) -> bool {
        match parse_bounds(&self.prefs.app_bounds) {
            Some((w, h)) => launcher::launch_package_in_card(pkg, w, h),
            None => launcher::launch_package(pkg),
        }
    }

    pub fn launch_map(&mut self) {
        let (name, pkg) = self.map_choice();
        if self.launch_pkg(&pkg) {
            self.toast(format!("打开 {name}"));
        } else {
            #[cfg(target_os = "android")]
            self.toast(format!("未找到 {name}：请先安装，或在「应用 → 桌面设置」切换默认地图"));
            #[cfg(not(target_os = "android"))]
            self.toast(format!("（PC 演示）打开 {name}"));
        }
    }

    pub fn launch_music(&mut self) {
        let (name, pkg) = self.music_choice();
        if self.launch_pkg(&pkg) {
            self.toast(format!("打开 {name}"));
        } else {
            #[cfg(target_os = "android")]
            self.toast(format!("未找到 {name}：请在「应用 → 桌面设置」切换默认音乐"));
            #[cfg(not(target_os = "android"))]
            self.toast(format!("（PC 演示）打开 {name}"));
        }
    }

    pub fn launch_dial(&mut self) {
        if launcher::launch_dialer() {
            // 系统拨号盘已打开，不弹 toast
        } else {
            #[cfg(target_os = "android")]
            self.toast("未找到系统拨号盘");
            #[cfg(not(target_os = "android"))]
            self.toast("（PC 演示）打开 蓝牙电话");
        }
    }

    /// 打开/关闭空调面板（点 Dock 温度数字、Esc、点幕布）。
    pub fn toggle_ac_panel(&mut self) {
        if self.ac_panel {
            self.ac_panel = false;
        } else {
            self.ac_panel = true;
            self.ac_t = 0.0;
            self.anim_until = self.t + 0.45;
        }
    }

    pub fn close_ac_panel(&mut self) {
        self.ac_panel = false;
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let (k1, k2, k3, left, right, up, down, space, esc, h, t, s, c, d, f, n, p, a) = ctx.input(|i| {
            (
                i.key_pressed(Key::Num1),
                i.key_pressed(Key::Num2),
                i.key_pressed(Key::Num3),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::H),
                i.key_pressed(Key::T),
                i.key_pressed(Key::S),
                i.key_pressed(Key::C),
                i.key_pressed(Key::D),
                i.key_pressed(Key::F),
                i.key_pressed(Key::N),
                i.key_pressed(Key::P),
                i.key_pressed(Key::A),
            )
        });
        if k1 || h {
            self.set_page(0);
        }
        if k2 {
            self.set_page(1);
        }
        if k3 || a {
            self.set_page(2);
        }
        if left {
            self.cmd(ControlCommand::TempDelta { passenger: false, delta: -0.5 });
        }
        if right {
            self.cmd(ControlCommand::TempDelta { passenger: false, delta: 0.5 });
        }
        if up {
            self.cmd(ControlCommand::FanDelta(1));
        }
        if down {
            self.cmd(ControlCommand::FanDelta(-1));
        }
        if space {
            self.media_control("toggle");
        }
        if n {
            self.media_control("next");
        }
        if p {
            self.media_control("prev");
        }
        if t {
            self.cycle_theme();
        }
        // c/d/f 是演示用快捷车控：只读数据源（车机/bridge）下不能假装成功
        if c || d || f {
            if self.read_only_source() {
                self.toast("只读数据源 · 车控指令未下发");
            } else {
                if c {
                    self.cmd(ControlCommand::ToggleCharging);
                    let on = self.v.charging;
                    self.toast(if on { "已插枪 · 交流充电 6.6 kW" } else { "已拔枪 · 停止充电" });
                }
                if d {
                    self.cmd(ControlCommand::ToggleDriverDoor);
                    let open = self.v.doors.fl;
                    self.toast(if open { "主驾车门已打开" } else { "主驾车门已关闭" });
                }
                if f {
                    self.cmd(ControlCommand::ToggleDefrost);
                    self.toast(if self.v.ac.defrost { "前风挡除雾 开" } else { "前风挡除雾 关" });
                }
            }
        }
        if s {
            let path = std::env::var("TMPDIR")
                .or_else(|_| std::env::var("TEMP"))
                .unwrap_or_else(|_| ".".into());
            let p = format!("{path}/dlink_shot_{}.png", self.frame);
            // 交互式截图：保存后弹 toast 继续运行，不退出程序
            self.request_shot(p, false);
        }
        if esc {
            if self.link.guide_open {
                self.link.guide_open = false;
            } else if self.ai.open {
                self.ai.open = false;
            } else if self.accent_dialog {
                self.accent_dialog = false;
            } else if self.trunk_confirm.is_some() {
                self.trunk_confirm = None;
            } else if self.ac_panel {
                self.ac_panel = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn cycle_theme(&mut self) {
        self.theme_mode = match self.theme_mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Auto,
            ThemeMode::Auto => ThemeMode::Dark,
        };
        let name = match self.theme_mode {
            ThemeMode::Dark => "深色主题",
            ThemeMode::Light => "浅色主题",
            ThemeMode::Auto => "跟随时间自动切换",
        };
        self.toast(name);
    }

    pub fn set_theme(&mut self, m: ThemeMode) {
        if self.theme_mode != m {
            self.theme_mode = m;
            let name = match m {
                ThemeMode::Dark => "深色主题",
                ThemeMode::Light => "浅色主题",
                ThemeMode::Auto => "跟随时间自动切换",
            };
            self.toast(name);
        }
    }

    pub fn request_shot(&mut self, path: String, exit_after: bool) {
        if self.shot.is_some() {
            return;
        }
        self.shot = Some(ShotCfg {
            path,
            wait_frames: 2,
            requested: false,
            exit_after,
            done: Arc::new(AtomicBool::new(false)),
            error: Arc::new(AtomicBool::new(false)),
        });
    }

    fn update_clock(&mut self) {
        if let Some((h, m)) = self.clock_override {
            let secs = (self.t as u32) % 60;
            self.now_hms = (h, m, secs);
        } else {
            let now = chrono::Local::now();
            use chrono::{Datelike, Timelike};
            self.now_hms = (now.hour(), now.minute(), now.second());
            self.weekday = now.weekday().number_from_monday();
            self.date_md = (now.month(), now.day());
        }
    }
}

pub fn is_night(hour: u32) -> bool {
    !(6..18).contains(&hour)
}

pub fn weekday_cn(w: u32) -> &'static str {
    match w {
        1 => "周一",
        2 => "周二",
        3 => "周三",
        4 => "周四",
        5 => "周五",
        6 => "周六",
        _ => "周日",
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui_impl(ui);
    }
}

impl App {
    /// 绘制一帧（eframe 入口与 headless 交互测试共用）。
    pub fn ui_impl(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let frame_t0 = std::time::Instant::now();
        self.frame += 1;
        // 调试：DLINK_DEMO_BENCH=1 启动后自动跑一轮帧率实测（PC/车机用同一套代码出 [bench] 日志）
        // 在第 16 帧才起测：前几帧要预烘焙 4 页底图（~35ms/页），不能算进实测样本里
        if self.frame == 16 && std::env::var("DLINK_DEMO_BENCH").is_ok() {
            self.start_bench();
        }
        // 后台线程（AI 请求 / 检查更新）结果轮询（无锁 try_recv）
        self.poll_ai();
        self.poll_update();
        self.poll_link();
        // 帧间隔用 egui 的真实时间轴（`i.time`），不用 `stable_dt`：
        // 我们走 `request_repaint_after`（延迟重绘 → egui 认为上一帧没要求立即重绘），
        // egui 会把 `stable_dt` 回退成 `predicted_dt`（≈1/60）→ 30fps 模式 App 时钟只走 0.5×
        // （实测 30fps 一轮 10s bench 跑了 19.9s 真实时间 / 569 帧；动画、toast 超时同步被拉长）。
        let now_s = ctx.input(|i| i.time);
        let raw_dt_in = if self.last_time > 0.0 && now_s > self.last_time {
            (now_s - self.last_time) as f32
        } else {
            1.0 / 60.0
        };
        self.last_time = now_s;
        // 休眠/后台回来（息屏、切走再回来）：间隔 > 5s 视为唤醒，清掉残留瞬时状态并立刻全速重绘 1.5s
        let woke = raw_dt_in > 5.0;
        let raw_dt = raw_dt_in.clamp(0.001, 3.0);
        let dt = raw_dt.clamp(0.001, 0.1);
        self.dt = dt;
        self.t += raw_dt;
        self.page_t += dt;
        if woke {
            self.toast = None;
            self.apps_opened = None;
            self.swipe_start = None;
            self.page_t = 5.0; // 不让切页动画在唤醒时重播
            self.anim_until = self.t + 1.5;
            eprintln!("[dlink] wake after {:.1}s sleep", raw_dt_in);
        }

        // ---- 帧率实测：每帧记间隔，每 BENCH_FLIP_SECS 自动翻页（home → vehicle → apps 循环）
        let flip = self.bench.as_mut().and_then(|b| b.on_frame_start(frame_t0, self.t));
        if let Some(p) = flip {
            self.set_page(p);
        }

        // 任何输入都让界面在接下来 1.5 s 内按 anim_fps 动起来
        let touched = ctx.input(|i| {
            i.pointer.any_down() || i.pointer.any_pressed() || i.pointer.any_released() || !i.events.is_empty()
        });
        if touched {
            // 交互后只全速重绘 0.9s（悬停/按压动画最长 0.14s，页面滑入 0.28s，留足余量又省电）
            self.anim_until = self.t + 0.9;
        }

        self.update_clock();

        // ---- vehicle data ----
        self.v = self.src.poll(dt);
        self.source_label = self.src.source_name();
        // 真实媒体：bridge 行里带 mt/ma/mp/mpos（来自 `dumpsys media_session`）时覆盖演示歌单
        self.media_real = self.v.media_title.is_some();
        if let Some(t) = &self.v.media_title {
            self.media.title = t.clone();
            self.media.artist = self.v.media_artist.clone().unwrap_or_default();
            self.media.album.clear();
            self.media.svc = "蓝牙音乐".to_string();
            self.media.playing = self.v.media_playing.unwrap_or(false);
            if let Some(p) = self.v.media_pos_s {
                self.media.pos = p;
            }
            self.media.dur = 0.0;
        }
        if self.v.data_valid {
            self.disp_soc = theme::ease(self.disp_soc, self.v.soc, 3.5, dt);
            self.disp_range = theme::ease(self.disp_range, self.v.range_km, 3.5, dt);
        }
        self.disp_speed = theme::ease(self.disp_speed, self.v.speed_kmh, 5.0, dt);
        if self.ac_panel {
            self.ac_t += dt;
        } else {
            self.ac_t = 0.0;
        }
        if let Some(t) = &mut self.trunk_confirm {
            *t += dt;
        }
        // 只有「正在动」的时候才推进装饰动画（风扇旋转、导航车标），静止时图形保持不重绘
        let mut animating = self.shot.is_some()
            || self.accent_dialog
            || self.trunk_confirm.map(|t| t < 0.35).unwrap_or(false)
            || (self.ac_panel && self.ac_t < 0.30)
            || self.toast.is_some()
            || self.apps_opened.is_some()
            || self.page_t < 0.8
            || self.t < self.anim_until
            || self.frame <= 3
            || self.ai.open
            || self.ai.busy
            || self.link.busy
            || self.link.guide_open
            || self.bench.is_some()
            || self.upd.state == crate::update::UpdState::Checking;
        if animating && self.v.ac.on {
            self.fan_angle += dt * (1.2 + self.v.ac.fan as f32 * 0.9);
        }
        // ---- media ----
        if self.media.playing && !self.media_real {
            self.media.pos += raw_dt.min(2.0);
            if self.media.pos >= self.media.dur {
                self.media.next();
            }
        }
        // ---- nav ----
        if animating {
            self.nav.progress = (self.nav.progress + dt * 0.0025) % 1.0;
        }
        // toast/高亮计时用真实时间（空闲 1Hz 帧下 dt 被截到 0.1 会让 toast 拖 10 倍时长）
        if let Some((_, el)) = &mut self.toast {
            *el += raw_dt.min(0.5);
            if *el > 2.4 {
                self.toast = None;
            }
        }
        if let Some((_, el)) = &mut self.apps_opened {
            *el += raw_dt.min(0.5);
            if *el > 3.0 {
                self.apps_opened = None;
            }
        }

        self.handle_keys(ctx);
        // 调试钩子：DLINK_DEMO_SWIPE=<帧号> 在第 N 帧自动翻下一页（用于截切页动效）
        if let Ok(v) = std::env::var("DLINK_DEMO_SWIPE") {
            if let Ok(f) = v.parse::<u32>() {
                if self.frame == f {
                    let next = (self.page + 1).min(2);
                    self.set_page(next);
                }
            }
        }
        // ---- 三指手势（DiLink 5.0 / 宋 L 同款）：三指上下滑调主驾温度、左右滑调风量 ----
        {
            let tev: Vec<(u64, egui::TouchPhase, egui::Pos2)> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Touch { id, phase, pos, .. } => Some((id.0, *phase, *pos)),
                        _ => None,
                    })
                    .collect()
            });
            for (id, phase, pos) in tev {
                match phase {
                    egui::TouchPhase::Start | egui::TouchPhase::Move => {
                        self.touches.insert(id, pos);
                    }
                    egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                        self.touches.remove(&id);
                    }
                }
            }
            if self.touches.len() >= 3 {
                self.multi_touch_seen = true;
                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                for pt in self.touches.values() {
                    sx += pt.x;
                    sy += pt.y;
                }
                let n = self.touches.len() as f32;
                let c = egui::pos2(sx / n, sy / n);
                if self.tf_start.is_none() {
                    self.tf_start = Some(c);
                }
                self.tf_last = Some(c);
            } else if let Some(start) = self.tf_start.take() {
                if let Some(last) = self.tf_last.take() {
                    let dv = last - start;
                    if dv.length() > 70.0 {
                        if dv.x.abs() > dv.y.abs() {
                            let step: i8 = if dv.x > 0.0 { 1 } else { -1 };
                            if self.cmd(ControlCommand::FanDelta(step)) {
                                self.toast(format!("三指滑动 · 风量 {} 档", self.v.ac.fan));
                            }
                        } else {
                            // 上滑升温、下滑降温（0.5°C/次）
                            let delta = if dv.y < 0.0 { 0.5 } else { -0.5 };
                            if self.cmd(ControlCommand::TempDelta { passenger: false, delta }) {
                                self.toast(format!("三指滑动 · 主驾 {:.1}°C", self.v.ac.temp_driver));
                            }
                        }
                        self.anim_until = self.t + 1.0;
                    }
                }
            } else {
                self.tf_last = None;
            }
        }
        // 左右滑动切页（触摸屏主操作）：按下→抬起，横向位移 > 110、纵向 < 70，且不是从 Dock 区起手
        {
            let (pressed_at, released, ptr) = ctx.input(|i| {
                let p = if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None };
                (p, i.pointer.any_released(), i.pointer.interact_pos())
            });
            if let Some(p) = pressed_at {
                self.swipe_start = Some(p);
            }
            if released && (self.ac_panel || self.trunk_confirm.is_some()) {
                self.swipe_start = None;
            } else if released {
                if self.multi_touch_seen {
                    // 三指手势的抬手不要被当成单指滑动切页
                    self.swipe_start = None;
                    self.multi_touch_seen = false;
                } else if let (Some(s), Some(e)) = (self.swipe_start.take(), ptr) {
                    let dx = e.x - s.x;
                    let dy = (e.y - s.y).abs();
                    let h = ctx.content_rect().height();
                    if dx.abs() > 110.0 && dy < 70.0 && s.y < h * 0.87 {
                        if dx < 0.0 {
                            if self.page < 3 {
                                self.set_page(self.page + 1);
                            }
                        } else {
                            self.set_page(self.page.saturating_sub(1));
                        }
                        self.anim_until = self.t + 0.6;
                    }
                }
            }
        }
        // 键盘/点击可能刚改了页面、弹了 toast，重新评估这一帧是否要连续重绘
        animating = animating
            || self.toast.is_some()
            || self.apps_opened.is_some()
            || self.page_t < 0.8
            || self.t < self.anim_until
            || self.bench.is_some();
        self.pal = theme::resolve_palette(self.theme_mode, self.is_night()).with_accent(self.accent);

        let pal = self.pal;
        let full = ui.max_rect();
        // BYD 原生底栏（返回/主页/多任务/相机…）是系统窗口、盖在我们 Dock 上方，第三方桌面藏不掉：
        // 按 `bottom_inset`（设计像素，车机默认 90 / PC 0）把画布底部让出来，整页等比缩进
        // `1080 - inset` 的高度里，Dock 就抬到系统栏上面；让出来的底部条涂成背景色。
        let screen = usable_rect(full, self.prefs.bottom_inset as f32);
        if screen.max.y < full.max.y {
            let band = egui::Rect::from_min_max(egui::pos2(full.min.x, screen.max.y), full.max);
            ui.painter().rect_filled(band, 0.0, pal.bg_bottom);
        }
        let cv = Cv::new(ui, screen, pal);
        // 静态底图 = 渐变 + 光晕 + 本页所有卡片底板/描边/阴影 + Dock，按 (主题, 页面, 尺寸) 烘焙成一张纹理，
        // 每帧只画一个 quad；相应的 cv.card() / Dock 底板会自动跳过。
        // 滑入动画期间卡片会跟着页面位移，所以那 0.28s 用「无卡片」的小纹理 + 逐帧画卡片，动画结束切回烘焙图。
        let pp = ctx.pixels_per_point();
        let pw = (screen.width() * pp).round() as u32;
        let ph = (screen.height() * pp).round() as u32;
        let key: BgKey = (pal.dark, self.page, pw, ph, accent_rgb(self.accent));
        let need_bake = !self.bg.iter().any(|(k, _)| *k == key);
        // DLINK_LIVE_CARDS=1：不烘焙卡片（A/B 对比/排查用）
        let live_cards = std::env::var("DLINK_LIVE_CARDS").is_ok();
        let cards = if live_cards { Vec::new() } else { theme::page_cards(self.page, &pal) };
        if need_bake {
            self.bake_and_cache(ctx, &pal, self.page, pw, ph, screen.width(), screen.height());
            // 烘焙这一帧会明显超时（长帧），把切页动画计时归零，滑入动画从下一帧重新开始、不被长帧吞掉
            if self.page_t < 0.28 {
                self.page_t = 0.0;
            }
        }

        // 切页滑入：0.28s 缓出，新页从翻页方向偏 72 单位滑到位；静止时 dx = 0，无额外开销
        let tr = (self.page_t / 0.28).clamp(0.0, 1.0);
        let dx = if tr < 1.0 { self.page_dir * 72.0 * (1.0 - theme::ease_out_cubic(tr)) } else { 0.0 };
        let sliding = dx.abs() > 0.01;

        // 预烘焙其它页：首帧之后每帧最多烘一页（换主题/尺寸/强调色时自动重新排队），
        // 这样首次翻页不会在翻页那一帧现烘（PC 实测翻页帧 update 55ms / 帧间隔 196ms 的尖峰就是它）。
        if !live_cards {
            let pkey4 = (pal.dark, pw, ph, accent_rgb(self.accent));
            if self.prebake_key != Some(pkey4) {
                self.prebake_key = Some(pkey4);
                self.prebake = (0..4).filter(|p| *p != self.page).collect();
            }
            if !sliding && self.frame > 1 {
                // 先预热切页用的无卡片小图（640x360），再逐帧烘一页整页底图
                let pkey: PlainKey = (pal.dark, pw, ph, accent_rgb(self.accent));
                if self.bg_plain.as_ref().map(|(k, _)| *k != pkey).unwrap_or(true) {
                    let img = theme::bake_scene(&pal, 640, 360, screen.width(), screen.height(), &[]);
                    let tex = ctx.load_texture("dl_bg_plain", img, egui::TextureOptions::LINEAR);
                    self.bg_plain = Some((pkey, tex));
                }
                if let Some(p) = self.prebake.pop() {
                    self.bake_and_cache(ctx, &pal, p, pw, ph, screen.width(), screen.height());
                }
            }
        }

        let mut cv = cv;
        if sliding {
            let pkey: PlainKey = (pal.dark, pw, ph, accent_rgb(self.accent));
            if self.bg_plain.as_ref().map(|(k, _)| *k != pkey).unwrap_or(true) {
                let img = theme::bake_scene(&pal, 640, 360, screen.width(), screen.height(), &[]);
                let tex = ctx.load_texture("dl_bg_plain", img, egui::TextureOptions::LINEAR);
                self.bg_plain = Some((pkey, tex));
            }
            if let Some((_, tex)) = &self.bg_plain {
                cv.p.image(
                    tex.id(),
                    screen,
                    egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            // 滑入期间不填 baked → 页面把卡片（含阴影）画在平移后的画布上
        } else {
            cv.baked = cards.iter().map(|c| c.r).collect();
            if let Some((_, tex)) = self.bg.iter().find(|(k, _)| *k == key) {
                cv.p.image(
                    tex.id(),
                    screen,
                    egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }

        let pcv = if sliding { cv.shift(dx, 0.0) } else { cv.clone() };
        let pcv = &pcv;
        match self.page {
            0 => home::draw(ui, pcv, self),
            1 => vehicle::draw(ui, pcv, self),
            2 => apps::draw(ui, pcv, self),
            _ => settings::draw(ui, pcv, self),
        }

        chrome::status_bar(ui, &cv, self);
        chrome::dock(ui, &cv, self);
        if self.ac_panel {
            acpanel::draw(ui, &cv, self);
        }
        if self.trunk_confirm.is_some() {
            vehicle::trunk_confirm(ui, &cv, self);
        }
        if self.accent_dialog {
            settings::accent_dialog(ui, &cv, self);
        }
        if self.ai.open {
            ai::panel(ui, &cv, self);
        }
        if self.link.guide_open {
            crate::link::guide_panel(ui, &cv, self);
        }
        chrome::toast(ui, &cv, self);

        // ---- screenshot / auto-exit ----
        if let Some(shot) = &mut self.shot {
            if !shot.requested && self.frame >= shot.wait_frames {
                shot.requested = true;
                let path = shot.path.clone();
                let done = shot.done.clone();
                let err = shot.error.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.resolution();
                    let mut bytes = Vec::with_capacity(w * h * 4);
                    for p in img.pixels() {
                        bytes.extend_from_slice(&p.to_array());
                    }
                    match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        Some(buf) => {
                            if let Some(parent) = std::path::Path::new(&path).parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            match buf.save(&path) {
                                Ok(()) => eprintln!("[dlink] screenshot saved: {path} ({w}x{h})"),
                                Err(e) => {
                                    eprintln!("[dlink] screenshot save failed: {e}");
                                    err.store(true, Ordering::SeqCst);
                                }
                            }
                        }
                        None => {
                            eprintln!("[dlink] screenshot buffer mismatch");
                            err.store(true, Ordering::SeqCst);
                        }
                    }
                    done.store(true, Ordering::SeqCst);
                });
            }
        }
        let mut shot_finish: Option<(bool, bool, String)> = None;
        if let Some(shot) = &self.shot {
            if shot.done.load(Ordering::SeqCst) {
                shot_finish = Some((shot.exit_after, shot.error.load(Ordering::SeqCst), shot.path.clone()));
            }
        }
        if let Some((exit_after, failed, path)) = shot_finish {
            if exit_after {
                std::process::exit(if failed { 1 } else { 0 });
            }
            self.shot = None;
            if failed {
                self.toast("截图保存失败");
            } else {
                self.toast(format!("截图已保存：{path}"));
            }
        }
        if let Some(max_s) = self.max_seconds {
            if self.start.elapsed().as_secs_f32() > max_s {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // ---- 帧调度：动画按 anim_fps（dlink.conf 可调，默认 60），静止时 1Hz ----
        // 不再无条件 request_repaint()——车机空闲时几乎不耗 CPU/GPU。
        let anim_fps = self.prefs.anim_fps.max(1);
        if animating {
            ctx.request_repaint_after(std::time::Duration::from_millis(1000 / anim_fps));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(IDLE_MS));
        }
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            eprintln!(
                "[dlink] init+first frame ready in {:.1} ms (incl. bg bake)",
                self.init_start.elapsed().as_secs_f32() * 1000.0
            );
        }
        if self.stats {
            self.stat_frames += 1;
            self.stat_cpu += frame_t0.elapsed().as_secs_f64();
            let el = self.stat_t0.elapsed().as_secs_f64();
            if el >= 5.0 {
                eprintln!(
                    "[stats] {:.1} fps | update {:.2} ms/frame | animating={} | target={}fps | frame #{}",
                    self.stat_frames as f64 / el,
                    self.stat_cpu * 1000.0 / self.stat_frames.max(1) as f64,
                    animating,
                    anim_fps,
                    self.frame
                );
                self.stat_frames = 0;
                self.stat_cpu = 0.0;
                self.stat_t0 = std::time::Instant::now();
            }
        }
        // ---- 帧率实测收尾：到 10 秒打一行 [bench] + toast ----
        let bench_done = if let Some(b) = self.bench.as_mut() {
            b.on_frame_end(frame_t0);
            b.is_done(self.t)
        } else {
            false
        };
        if bench_done {
            if let Some(b) = self.bench.take() {
                let target = self.prefs.anim_fps;
                eprintln!("{}", bench_summary(&b.intervals, &b.updates, target));
                let (fps, p95, drops) = bench_numbers(&b.intervals, target);
                self.toast(format!("测帧率完成：{fps:.1} fps · p95 {p95:.1} ms · 卡顿 {drops} 帧（详情 logcat）"));
            }
        }
    }
}

/// Design-space point helper (unused placeholder to keep imports tidy).
#[allow(dead_code)]
pub fn _p(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

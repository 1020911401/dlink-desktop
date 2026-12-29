//! AI 指令助手：把一句话交给 OpenAI 兼容的 `/chat/completions`（默认 DeepSeek），
//! 模型只回 JSON `{"say": "...", "actions": [...]}`，解析后落到现有车控 `ControlCommand` 上执行。
//!
//! - 配置（base_url / model / api_key）存 `dlink.conf`（Android），PC 可用环境变量 `DLINK_AI_KEY` 等联调。
//! - 请求在后台线程跑，`App::poll_ai` 每帧收结果，UI 线程不阻塞。
//! - 没有 key / 断网 / 模型胡说：`parse_plan` 严格校验，未知 action 丢弃并回报。

use super::app::App;
use crate::{acpanel, theme};
use eframe::egui::{self, Align2, Color32};
use std::sync::mpsc;

pub const DEFAULT_BASE: &str = "https://api.deepseek.com/v1";
pub const DEFAULT_MODEL: &str = "deepseek-chat";

/// 给模型的指令表（system prompt）。改动作集时同步改 `AiAction::from_json` 与 `apply`。
pub const ACTIONS_DOC: &str = r#"可用 action（JSON 字段名固定）：
{"action":"ac_temp","passenger":false,"target":22.0}   空调温度 target 16..30（passenger true=副驾）
{"action":"ac_on","on":true}                           空调开关
{"action":"fan","level":3}                             风量 0..7
{"action":"auto","on":true}                            AUTO 模式
{"action":"recirc","on":true}                          内循环
{"action":"defrost","on":true}                         前风挡除雾
{"action":"seat_heat","passenger":false,"level":2}     座椅加热 0..3
{"action":"scene","name":"一键清凉|一键温暖|小憩模式|洗车模式"}
{"action":"sunroof","pct":50}                          天窗开度 0..100
{"action":"sunshade","pct":50}                         遮阳帘开度 0..100
{"action":"trunk","open":false}                        后备箱
{"action":"soc_target","pct":40}                       保电目标 SOC 25..70
{"action":"soc_forced","forced":true}                  智能保电/强制保电
{"action":"page","name":"home|vehicle|apps|settings"}  切页
{"action":"launch","app":"map|music|dial"}             打开应用
{"action":"play","on":true}                            播放/暂停
{"action":"next"} / {"action":"prev"}                  下一首/上一首"#;

pub const SYSTEM_PROMPT: &str = r#"你是比亚迪宋 Pro DM-i 车机桌面的助手。根据用户的话决定要执行的车机动作。
只输出一个 JSON 对象，不要输出任何解释或 markdown：
{"say":"给用户的一句中文回复，不超过 24 个字","actions":[{...}]}
如果只是聊天/算不了，actions 返回空数组。不确定就不要乱猜车控指令。
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct AiConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self { base_url: DEFAULT_BASE.into(), model: DEFAULT_MODEL.into(), api_key: String::new() }
    }
}

impl AiConfig {
    pub fn ready(&self) -> bool {
        !self.api_key.trim().is_empty()
    }
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim().trim_end_matches('/'))
    }
}

/// 识别 OpenCode 网关：`Some(true)` = Go（需要 `x-opencode-session`），`Some(false)` = Zen 按量付费，
/// `None` = 其他 OpenAI 兼容网关（DeepSeek / Ollama / one-api …）。
/// 用户照 opencode 文档填 `https://opencode.ai/inference/openai/v1`（Zen）
/// 或 `https://opencode.ai/inference/go/openai/v1`（Go）都能命中。
pub fn opencode_route(base_url: &str) -> Option<bool> {
    let b = base_url.trim().trim_end_matches('/');
    if !b.contains("opencode.ai") {
        return None;
    }
    Some(b.contains("/inference/go/") || b.ends_with("/inference/go"))
}

#[derive(Clone, Debug, PartialEq)]
pub enum AiAction {
    AcTemp { passenger: bool, target: f32 },
    AcOn(bool),
    Fan(u8),
    Auto(bool),
    Recirc(bool),
    Defrost(bool),
    SeatHeat { passenger: bool, level: u8 },
    Scene(String),
    Sunroof(f32),
    Sunshade(f32),
    Trunk(bool),
    SocTarget(f32),
    SocForced(bool),
    Page(usize),
    Launch(String),
    Play(bool),
    Next,
    Prev,
}

impl AiAction {
    pub fn from_json(v: &serde_json::Value) -> Option<AiAction> {
        let name = v.get("action")?.as_str()?;
        let b = |k: &str| v.get(k).and_then(|x| x.as_bool());
        let n = |k: &str| v.get(k).and_then(|x| x.as_f64());
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
        Some(match name {
            "ac_temp" => AiAction::AcTemp { passenger: b("passenger").unwrap_or(false), target: n("target")?.clamp(16.0, 30.0) as f32 },
            "ac_on" => AiAction::AcOn(b("on")?),
            "fan" => AiAction::Fan(n("level")?.clamp(0.0, 7.0) as u8),
            "auto" => AiAction::Auto(b("on")?),
            "recirc" => AiAction::Recirc(b("on")?),
            "defrost" => AiAction::Defrost(b("on")?),
            "seat_heat" => AiAction::SeatHeat {
                passenger: b("passenger").unwrap_or(false),
                level: n("level")?.clamp(0.0, 3.0) as u8,
            },
            "scene" => AiAction::Scene(s("name")?),
            "sunroof" => AiAction::Sunroof(n("pct")?.clamp(0.0, 100.0) as f32),
            "sunshade" => AiAction::Sunshade(n("pct")?.clamp(0.0, 100.0) as f32),
            "trunk" => AiAction::Trunk(b("open")?),
            "soc_target" => AiAction::SocTarget(n("pct")?.clamp(25.0, 70.0) as f32),
            "soc_forced" => AiAction::SocForced(b("forced")?),
            "page" => AiAction::Page(match s("name")?.as_str() {
                "home" => 0,
                "vehicle" => 1,
                "apps" => 2,
                "settings" => 4,
                _ => return None,
            }),
            "launch" => AiAction::Launch(s("app")?),
            "play" => AiAction::Play(b("on")?),
            "next" => AiAction::Next,
            "prev" => AiAction::Prev,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiPlan {
    pub say: String,
    pub actions: Vec<AiAction>,
}

/// 解析模型回复：允许被 ```json 包住或前后有废话，取第一个 `{` 到最后一个 `}`。
pub fn parse_plan(content: &str) -> Result<AiPlan, String> {
    let (Some(a), Some(b)) = (content.find('{'), content.rfind('}')) else {
        return Err(format!("回复里没有 JSON：{}", truncate(content, 80)));
    };
    if b <= a {
        return Err("回复里的 JSON 不完整".into());
    }
    let v: serde_json::Value = serde_json::from_str(&content[a..=b]).map_err(|e| format!("JSON 解析失败：{e}"))?;
    let say = v.get("say").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut actions = Vec::new();
    if let Some(arr) = v.get("actions").and_then(|x| x.as_array()) {
        for a in arr {
            if let Some(act) = AiAction::from_json(a) {
                actions.push(act);
            }
        }
    }
    Ok(AiPlan { say, actions })
}

fn truncate(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{t}…")
    } else {
        t
    }
}

/// 当前车况摘要（放进 system prompt，模型才能说「已经 22 度了」）
pub fn state_summary(app: &App) -> String {
    let v = &app.v;
    format!(
        "当前状态：电量{:.0}% 续航{:.0}km SOC目标{:.0}% 保电{}；空调{} 主驾{:.1}度 副驾{:.1}度 风量{} 自动{} 内循环{} 除雾{} 主驾座椅{}；天窗{:.0}% 遮阳帘{:.0}% 后备箱{}；挡位{} 车速{:.0}km/h；当前页={}",
        v.soc,
        v.range_km,
        v.soc_hold_target,
        if v.soc_hold_forced { "强制" } else { "智能" },
        if v.ac.on { "开" } else { "关" },
        v.ac.temp_driver,
        v.ac.temp_passenger,
        v.ac.fan,
        if v.ac.auto { "开" } else { "关" },
        if v.ac.recirc { "开" } else { "关" },
        if v.ac.defrost { "开" } else { "关" },
        v.ac.seat_heat_driver,
        v.sunroof,
        v.sunshade,
        if v.doors.trunk { "开" } else { "关" },
        v.gear.as_str(),
        v.speed_kmh,
        ["home", "vehicle", "apps", "settings"].get(app.page).copied().unwrap_or("home"),
    )
}

/// 同步请求（后台线程里调用）：用 **rig** 的经典 Agent + 标准 tool calling 跑一轮，
/// 工具调用只把动作记进候选列表，返回后由 UI 线程 `apply()` 真正执行。
pub fn request(cfg: &AiConfig, prompt: &str, summary: &str) -> Result<AiPlan, String> {
    if !cfg.ready() {
        return Err("还没有填 API key：点「配置」填写（DeepSeek 等 OpenAI 兼容接口）".into());
    }
    rig_backend::run(cfg, prompt, summary)
}

/// rig 接入层：`OpenAIConfig`（DeepSeek 等 OpenAI 兼容网关，走 `/chat/completions`）+ 16 个车控工具。
mod rig_backend {
    use super::{opencode_route, AiAction, AiConfig, AiPlan};
    use rig::agent::AgentBuilder;
    use rig::providers::openai::OpenAIConfig;
    use rig::tool::{Tool, ToolContext};
    use schemars::JsonSchema;
    use serde::Deserialize;
    use std::sync::{Arc, Mutex};

    type Rec = Arc<Mutex<Vec<AiAction>>>;

    #[derive(Debug, Deserialize, JsonSchema)]
    struct AcTempArgs {
        /// true = 副驾，false/省略 = 主驾
        passenger: Option<bool>,
        /// 目标温度 16–30 ℃
        target: f64,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct OnArgs {
        on: bool,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct FanArgs {
        /// 风量 0–7（0=关风扇，7=最大）
        level: u8,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct SeatArgs {
        passenger: Option<bool>,
        /// 0–3 档，0=关
        level: u8,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct SceneArgs {
        /// 一键清凉 / 一键温暖 / 小憩模式 / 洗车模式
        name: String,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct PctArgs {
        /// 0–100
        pct: f64,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct TrunkArgs {
        /// true=打开，false=关闭
        open: bool,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct ForcedArgs {
        /// true=强制保电，false=智能保电
        forced: bool,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct PageArgs {
        /// home / vehicle / apps / settings
        name: String,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct LaunchArgs {
        /// map / music / dial
        app: String,
    }
    #[derive(Debug, Deserialize, JsonSchema)]
    struct MediaArgs {
        /// play / pause / next / prev
        action: String,
    }

    macro_rules! car_tool {
        ($ty:ident, $name:literal, $desc:literal, $args:ty, |$a:ident| $mk:expr) => {
            struct $ty {
                rec: Rec,
            }
            impl Tool for $ty {
                const NAME: &'static str = $name;
                type Args = $args;
                type Output = String;
                type Error = std::io::Error;
                fn description(&self) -> String {
                    $desc.to_string()
                }
                fn parameters(&self) -> serde_json::Value {
                    serde_json::to_value(schemars::schema_for!($args)).unwrap_or_else(|_| serde_json::json!({"type":"object"}))
                }
                async fn call(&self, _ctx: &mut ToolContext, args: Self::Args) -> Result<String, std::io::Error> {
                    #[allow(unused_variables)]
                    let $a = args;
                    let act: Option<AiAction> = $mk;
                    match act {
                        Some(a) => {
                            self.rec.lock().unwrap().push(a);
                            Ok("ok".to_string())
                        }
                        None => Ok("unsupported".to_string()),
                    }
                }
            }
        };
    }

    car_tool!(AcTempTool, "ac_temp", "设置空调温度（主驾或副驾）", AcTempArgs, |a| Some(AiAction::AcTemp {
        passenger: a.passenger.unwrap_or(false),
        target: (a.target as f32).clamp(16.0, 30.0)
    }));
    car_tool!(AcOnTool, "ac_on", "打开或关闭空调", OnArgs, |a| Some(AiAction::AcOn(a.on)));
    car_tool!(FanTool, "fan", "设置风量档位 0–7", FanArgs, |a| Some(AiAction::Fan(a.level.min(7))));
    car_tool!(AutoTool, "auto", "打开或关闭自动空调 AUTO", OnArgs, |a| Some(AiAction::Auto(a.on)));
    car_tool!(RecircTool, "recirc", "打开或关闭内循环", OnArgs, |a| Some(AiAction::Recirc(a.on)));
    car_tool!(DefrostTool, "defrost", "打开或关闭前风挡除雾", OnArgs, |a| Some(AiAction::Defrost(a.on)));
    car_tool!(SeatTool, "seat_heat", "设置座椅加热 0–3 档", SeatArgs, |a| Some(AiAction::SeatHeat {
        passenger: a.passenger.unwrap_or(false),
        level: a.level.min(3)
    }));
    car_tool!(SceneTool, "scene", "执行快捷场景：一键清凉 / 一键温暖 / 小憩模式 / 洗车模式", SceneArgs, |a| Some(AiAction::Scene(a.name)));
    car_tool!(SunroofTool, "sunroof", "设置天窗开度 0–100%", PctArgs, |a| Some(AiAction::Sunroof((a.pct as f32).clamp(0.0, 100.0))));
    car_tool!(SunshadeTool, "sunshade", "设置遮阳帘开度 0–100%", PctArgs, |a| Some(AiAction::Sunshade((a.pct as f32).clamp(0.0, 100.0))));
    car_tool!(TrunkTool, "trunk", "打开或关闭后备箱", TrunkArgs, |a| Some(AiAction::Trunk(a.open)));
    car_tool!(SocTargetTool, "soc_target", "设置保电目标 SOC 25–70%", PctArgs, |a| Some(AiAction::SocTarget((a.pct as f32).clamp(25.0, 70.0))));
    car_tool!(SocForcedTool, "soc_forced", "切换智能保电 / 强制保电", ForcedArgs, |a| Some(AiAction::SocForced(a.forced)));
    car_tool!(PageTool, "page", "切换桌面页面：home / vehicle / apps / settings", PageArgs, |a| match a.name.as_str() {
        "home" => Some(AiAction::Page(0)),
        "vehicle" => Some(AiAction::Page(1)),
        "apps" => Some(AiAction::Page(2)),
        "settings" => Some(AiAction::Page(3)),
        _ => None
    });
    car_tool!(LaunchTool, "launch", "打开应用：map / music / dial", LaunchArgs, |a| match a.app.as_str() {
        "map" | "music" | "dial" => Some(AiAction::Launch(a.app)),
        _ => None
    });
    car_tool!(MediaTool, "media", "媒体控制：play / pause / next / prev", MediaArgs, |a| match a.action.as_str() {
        "play" => Some(AiAction::Play(true)),
        "pause" => Some(AiAction::Play(false)),
        "next" => Some(AiAction::Next),
        "prev" => Some(AiAction::Prev),
        _ => None
    });

    pub fn run(cfg: &AiConfig, prompt: &str, summary: &str) -> Result<AiPlan, String> {
        let rec: Rec = Arc::new(Mutex::new(Vec::new()));
        let key = cfg.api_key.trim();
        let base = cfg.base_url.trim().trim_end_matches('/');
        // OpenCode Zen / Go 用 rig 0.47 内置方言建客户端：
        //  - Go 方言会自动带 `x-opencode-session`（网关硬要求，缺了 400 MissingSessionID）
        //  - 方言自带 base URL 与 `/openai/v1/chat/completions` 路径，用户照文档填 base_url 就行
        let client = match opencode_route(base) {
            Some(true) => rig::providers::opencode::go_new(key),
            Some(false) => rig::providers::opencode::new(key),
            None => {
                let mut conf = OpenAIConfig::new(key.to_string());
                // 自定义网关地址（DeepSeek / Ollama / one-api …）：OpenAIConfig 的 base_url 直接改
                conf.base_url = base.to_string();
                conf.client()
            }
        };
        // 显式走 Chat Completions wire（OpenAI 方言的 completion() 默认是 /responses，DeepSeek 不认）
        let model = client.chat(cfg.model.trim().to_string());
        let agent = AgentBuilder::new(model)
            .preamble(format!("{}\n\n{}", super::SYSTEM_PROMPT_TOOLS_LINE, summary))
            .default_max_turns(6)
            .tool(AcTempTool { rec: rec.clone() })
            .tool(AcOnTool { rec: rec.clone() })
            .tool(FanTool { rec: rec.clone() })
            .tool(AutoTool { rec: rec.clone() })
            .tool(RecircTool { rec: rec.clone() })
            .tool(DefrostTool { rec: rec.clone() })
            .tool(SeatTool { rec: rec.clone() })
            .tool(SceneTool { rec: rec.clone() })
            .tool(SunroofTool { rec: rec.clone() })
            .tool(SunshadeTool { rec: rec.clone() })
            .tool(TrunkTool { rec: rec.clone() })
            .tool(SocTargetTool { rec: rec.clone() })
            .tool(SocForcedTool { rec: rec.clone() })
            .tool(PageTool { rec: rec.clone() })
            .tool(LaunchTool { rec: rec.clone() })
            .tool(MediaTool { rec: rec.clone() })
            .build();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("tokio runtime: {e}"))?;
        let out = rt.block_on(async move {
            let resp = agent.prompt(prompt).await.map_err(|e| format!("AI 请求失败：{e}"))?;
            Ok::<String, String>(resp.output())
        })?;
        let actions = rec.lock().map(|g| g.clone()).unwrap_or_default();
        Ok(AiPlan { say: out, actions })
    }
}

/// tool calling 模式的系统提示（与旧 content-JSON 的 `SYSTEM_PROMPT` 区分）
pub const SYSTEM_PROMPT_TOOLS_LINE: &str = "你是比亚迪宋 Pro DM-i 车机桌面的助手。用提供的工具执行用户的要求（可一次调多个），\
不要编造工具之外的动作。动作都调用完后，用一句不超过 24 个字的中文回复用户（直接说结果，不要提工具名）。";

/// 同步请求（后台线程里调用）：POST → 取 choices[0].message.content → parse_plan
#[allow(dead_code)]
pub fn request_openai_http(cfg: &AiConfig, prompt: &str, summary: &str) -> Result<AiPlan, String> {
    if !cfg.ready() {
        return Err("还没有填 API key：点「设置」填写（DeepSeek 等 OpenAI 兼容接口）".into());
    }
    let system = format!("{SYSTEM_PROMPT}\n{ACTIONS_DOC}\n{summary}");
    let body = serde_json::json!({
        "model": cfg.model.trim(),
        "temperature": 0.2,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": prompt}
        ]
    });
    let resp = ureq::post(&cfg.endpoint())
        .set("Authorization", &format!("Bearer {}", cfg.api_key.trim()))
        .set("Content-Type", "application/json")
        .set("User-Agent", "dlink-desktop")
        .timeout(std::time::Duration::from_secs(25))
        .send_json(body)
        .map_err(|e| format!("AI 请求失败：{e}"))?;
    let text = resp.into_string().map_err(|e| format!("读响应失败：{e}"))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("响应不是 JSON：{e}"))?;
    let content = v
        .pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .ok_or_else(|| format!("响应里没有 choices[0].message.content：{}", truncate(&text, 120)))?;
    parse_plan(content)
}

/// 执行动作，返回给人看的已执行列表（同时写 toast）。
pub fn apply(app: &mut App, plan: &AiPlan) -> Vec<String> {
    let mut done: Vec<String> = Vec::new();
    let read_only = app.read_only_source();
    for act in &plan.actions {
        match act {
            AiAction::AcTemp { passenger, target } => {
                let cur = if *passenger { app.v.ac.temp_passenger } else { app.v.ac.temp_driver };
                let delta = ((target - cur) * 2.0).round() / 2.0;
                if delta.abs() >= 0.25 && app.cmd(dlink_signals::ControlCommand::TempDelta { passenger: *passenger, delta }) {
                    let now = if *passenger { app.v.ac.temp_passenger } else { app.v.ac.temp_driver };
                    done.push(format!("{} {}°C", if *passenger { "副驾" } else { "主驾" }, theme::fmt_temp(now)));
                }
            }
            AiAction::AcOn(on) => {
                if app.v.ac.on != *on {
                    if app.cmd(dlink_signals::ControlCommand::ToggleAc) {
                        done.push(if *on { "空调 开".into() } else { "空调 关".to_string() });
                    }
                }
            }
            AiAction::Fan(level) => {
                let cur = app.v.ac.fan as i32;
                if cur != *level as i32 && app.cmd(dlink_signals::ControlCommand::FanDelta(*level as i8 - cur as i8)) {
                    done.push(format!("风量 {} 档", app.v.ac.fan));
                }
            }
            AiAction::Auto(on) => {
                if app.v.ac.auto != *on && app.cmd(dlink_signals::ControlCommand::ToggleAuto) {
                    done.push(if *on { "自动空调 开".into() } else { "自动空调 关".to_string() });
                }
            }
            AiAction::Recirc(on) => {
                if app.v.ac.recirc != *on && app.cmd(dlink_signals::ControlCommand::ToggleRecirc) {
                    done.push(if *on { "内循环 开".into() } else { "内循环 关".to_string() });
                }
            }
            AiAction::Defrost(on) => {
                if app.v.ac.defrost != *on && app.cmd(dlink_signals::ControlCommand::ToggleDefrost) {
                    done.push(if *on { "除雾 开".into() } else { "除雾 关".to_string() });
                }
            }
            AiAction::SeatHeat { passenger, level } => {
                let cur = if *passenger { app.v.ac.seat_heat_passenger } else { app.v.ac.seat_heat_driver } as i8;
                if cur != *level as i8
                    && app.cmd(dlink_signals::ControlCommand::SeatHeatDelta { passenger: *passenger, delta: *level as i8 - cur })
                {
                    let now = if *passenger { app.v.ac.seat_heat_passenger } else { app.v.ac.seat_heat_driver };
                    done.push(format!("{}座椅加热 {} 档", if *passenger { "副驾" } else { "主驾" }, now));
                }
            }
            AiAction::Scene(name) => {
                if let Some(idx) = scene_index(name) {
                    acpanel::apply_scene(app, idx);
                    done.push(format!("场景：{}", scene_name(idx)));
                } else {
                    done.push(format!("未知场景：{name}"));
                }
            }
            AiAction::Sunroof(pct) => {
                let cur = app.v.sunroof;
                if (cur - *pct).abs() >= 1.0 && app.cmd(dlink_signals::ControlCommand::SunroofDelta(pct - cur)) {
                    done.push(format!("天窗 {:.0}%", app.v.sunroof));
                }
            }
            AiAction::Sunshade(pct) => {
                let cur = app.v.sunshade;
                if (cur - *pct).abs() >= 1.0 && app.cmd(dlink_signals::ControlCommand::SunshadeDelta(pct - cur)) {
                    done.push(format!("遮阳帘 {:.0}%", app.v.sunshade));
                }
            }
            AiAction::Trunk(open) => {
                if app.v.doors.trunk != *open {
                    if *open {
                        app.trunk_confirm = Some(0.0);
                        done.push("后备箱 待确认（点确认后开启）".into());
                    } else if app.cmd(dlink_signals::ControlCommand::ToggleTrunk) {
                        done.push("后备箱 已关".into());
                    }
                }
            }
            AiAction::SocTarget(pct) => {
                let cur = app.v.soc_hold_target;
                if (cur - *pct).abs() >= 0.5 && app.cmd(dlink_signals::ControlCommand::SocTargetDelta(pct - cur)) {
                    done.push(format!("保电目标 {:.0}%", app.v.soc_hold_target));
                }
            }
            AiAction::SocForced(forced) => {
                if app.v.soc_hold_forced != *forced && app.cmd(dlink_signals::ControlCommand::ToggleSocForced) {
                    done.push(if *forced { "强制保电".into() } else { "智能保电".to_string() });
                }
            }
            AiAction::Page(n) => {
                app.set_page(*n);
                done.push(format!("切到{}", ["桌面", "车辆", "应用", "设置"].get(*n).copied().unwrap_or("桌面")));
            }
            AiAction::Launch(app_name) => {
                let ok = match app_name.as_str() {
                    "map" => {
                        app.launch_map();
                        true
                    }
                    "music" => {
                        app.launch_music();
                        true
                    }
                    "dial" => {
                        app.launch_dial();
                        true
                    }
                    _ => false,
                };
                if ok {
                    done.push(format!("打开{}", match app_name.as_str() {
                        "map" => "地图",
                        "music" => "音乐",
                        _ => "电话",
                    }));
                }
            }
            AiAction::Play(on) => {
                if app.media.playing != *on {
                    app.media_control("toggle");
                }
                done.push(if *on { "播放".into() } else { "暂停".to_string() });
            }
            AiAction::Next => {
                app.media_control("next");
                done.push(format!("下一首：{}", app.media.title));
            }
            AiAction::Prev => {
                app.media_control("prev");
                done.push(format!("上一首：{}", app.media.title));
            }
        }
    }
    if read_only && !done.is_empty() {
        // 只读数据源时 app.cmd 已弹「只读」提示且状态不变：不把未生效的动作说成已执行
        done.retain(|d| d.starts_with("场景") || d.starts_with("切到") || d.starts_with("打开") || d.starts_with("播放") || d.starts_with("暂停") || d.starts_with("下一首") || d.starts_with("上一首"));
    }
    if let Some(last) = done.last() {
        app.toast(format!("AI：{}", last));
    }
    done
}

pub fn scene_index(name: &str) -> Option<usize> {
    let n = name.trim();
    if n.contains("清凉") {
        Some(0)
    } else if n.contains("温暖") {
        Some(1)
    } else if n.contains("小憩") {
        Some(2)
    } else if n.contains("洗车") {
        Some(3)
    } else {
        None
    }
}

pub fn scene_name(idx: usize) -> &'static str {
    ["一键清凉", "一键温暖", "小憩模式", "洗车模式"][idx.min(3)]
}

// ---------------------------------------------------------------------------
// 面板 UI 状态（挂在 App 上）
// ---------------------------------------------------------------------------

pub struct AiUi {
    pub open: bool,
    pub input: String,
    pub busy: bool,
    pub say: Option<String>,
    pub applied: Vec<String>,
    pub err: Option<String>,
    /// 配置区是否展开（endpoint / model / key）
    pub cfg_open: bool,
    pub cfg: AiConfig,
    pub rx: Option<mpsc::Receiver<Result<AiPlan, String>>>,
}

impl Default for AiUi {
    fn default() -> Self {
        Self {
            open: false,
            input: String::new(),
            busy: false,
            say: None,
            applied: Vec::new(),
            err: None,
            cfg_open: false,
            cfg: AiConfig::default(),
            rx: None,
        }
    }
}

/// 面板里的一行快捷指令（车机上不用打字也能用）
pub const QUICK: [&str; 6] = ["我有点冷", "开空调 22 度", "风量大一点", "一键清凉", "去景洪市人民医院", "放周杰伦的歌"];

impl App {
    /// 发起一次 AI 指令（后台线程请求，返回后 `poll_ai` 应用）
    pub fn ai_send(&mut self, prompt: &str) {
        let p = prompt.trim().to_string();
        if p.is_empty() || self.ai.busy {
            return;
        }
        if !self.ai.cfg.ready() {
            self.ai.err = Some("还没有填 API key：点「配置」填写（DeepSeek 等 OpenAI 兼容接口）".into());
            self.ai.cfg_open = true;
            self.ai.open = true;
            return;
        }
        self.ai.busy = true;
        self.ai.err = None;
        self.ai.say = None;
        self.ai.applied.clear();
        self.ai.input.clear();
        let cfg = self.ai.cfg.clone();
        let summary = state_summary(self);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(request(&cfg, &p, &summary));
        });
        self.ai.rx = Some(rx);
    }

    pub fn poll_ai(&mut self) {
        let Some(rx) = &self.ai.rx else { return };
        let got = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("请求线程异常退出".to_string()),
        };
        self.ai.rx = None;
        self.ai.busy = false;
        match got {
            Ok(plan) => {
                self.ai.say = Some(if plan.say.is_empty() {
                    if plan.actions.is_empty() { "没有对应动作".into() } else { "好".into() }
                } else {
                    plan.say.clone()
                });
                self.ai.applied = apply(self, &plan);
            }
            Err(e) => {
                self.ai.err = Some(e);
            }
        }
    }
}

/// 绘制 AI 助手弹层（设置页 / 面板按钮打开）。`cv` 为全屏画布。
pub fn panel(ui: &mut egui::Ui, cv: &theme::Cv, app: &mut App) {
    use crate::theme::{dr, hit, mix, with_alpha};
    let pal = cv.pal;
    let scrim = dr(0.0, 0.0, 1920.0, 1080.0);
    cv.fill(scrim, 0.0, Color32::from_black_alpha(0x66));
    let panel = dr(220.0, 120.0, 1480.0, 800.0);
    // 点面板外关闭（面板内控件后画，点击优先归它们）
    let outside = hit(ui, cv, scrim, "ai_scrim");
    if outside.clicked() {
        if let Some(p) = outside.interact_pointer_pos() {
            if !cv.sr(panel).contains(p) {
                app.ai.open = false;
                return;
            }
        }
    }
    cv.shadow(panel, 36.0);
    cv.fill(panel, 36.0, pal.sheet());
    cv.stroke(panel, 36.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);

    // 标题 + 关闭
    cv.text(264.0, 166.0, Align2::LEFT_CENTER, "AI 助手", 26.0, true, pal.text);
    cv.text(390.0, 168.0, Align2::LEFT_CENTER, "说一句话，自动调空调/导航/音乐", 15.0, false, pal.text3);
    let close = dr(1580.0, 142.0, 92.0, 48.0);
    let cresp = hit(ui, cv, close, "ai_close");
    cv.fill(close, 24.0, if cresp.hovered() { pal.card_hi } else { pal.chip_bg() });
    cv.text(close.center().x, close.center().y - 1.0, Align2::CENTER_CENTER, "关闭", 16.0, false, pal.text);
    if cresp.clicked() {
        app.ai.open = false;
        return;
    }

    // 快捷指令 chips
    let mut x = 264.0;
    for (i, q) in QUICK.iter().enumerate() {
        let w = cv.tw(q, 15.0, false) + 34.0;
        let r = dr(x, 200.0, w, 42.0);
        let resp = hit(ui, cv, r, ("ai_quick", i));
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        cv.fill(r, 21.0, mix(pal.chip_bg(), with_alpha(pal.accent, 0.55), hn));
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, q, 15.0, false, mix(pal.text2, pal.text, hn));
        if resp.clicked() {
            app.ai_send(q);
        }
        x += w + 12.0;
    }

    // 输入框（egui TextEdit 放在玻璃底上）
    let edit_r = dr(264.0, 262.0, 1150.0, 64.0);
    cv.fill(edit_r, 32.0, with_alpha(Color32::WHITE, if pal.dark { 0.08 } else { 0.7 }));
    cv.stroke(edit_r, 32.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);
    {
        let sr = cv.sr(dr(288.0, 270.0, 1100.0, 48.0));
        let out = ui.put(
            sr,
            egui::TextEdit::singleline(&mut app.ai.input)
                .frame(egui::Frame::NONE)
                .hint_text("例如：我有点冷 / 开空调 22 度 / 去景洪市人民医院")
                .text_color(pal.text)
                .font(cv.font(20.0, false)),
        );
        if out.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let p = app.ai.input.clone();
            app.ai_send(&p);
        }
    }
    let send = dr(1430.0, 262.0, 226.0, 64.0);
    let sresp = hit(ui, cv, send, "ai_send");
    let shn = theme::anim_bool(cv, sresp.id.with("h"), sresp.hovered(), 0.12);
    let busy = app.ai.busy;
    cv.fill(send, 32.0, if busy { with_alpha(pal.accent, 0.45) } else { mix(pal.accent, Color32::WHITE, 0.12 * shn) });
    cv.text(send.center().x, send.center().y - 1.0, Align2::CENTER_CENTER, if busy { "思考中…" } else { "发送" }, 19.0, true, Color32::WHITE);
    if sresp.clicked() && !busy {
        let p = app.ai.input.clone();
        app.ai_send(&p);
    }

    // 结果区
    let mut y = 352.0;
    if let Some(say) = &app.ai.say {
        cv.fill(dr(264.0, y, 1392.0, 60.0), 26.0, with_alpha(pal.accent, 0.16));
        cv.text(290.0, y + 29.0, Align2::LEFT_CENTER, say, 21.0, true, pal.text);
        y += 74.0;
    }
    if let Some(err) = &app.ai.err {
        cv.fill(dr(264.0, y, 1392.0, 60.0), 26.0, with_alpha(pal.bad, 0.16));
        cv.text_fit(290.0, y + 29.0, Align2::LEFT_CENTER, err, 18.0, false, pal.bad, 1340.0);
        y += 74.0;
    }
    if !app.ai.applied.is_empty() {
        cv.text(264.0, y + 12.0, Align2::LEFT_CENTER, "已执行", 15.0, false, pal.text3);
        let mut ax = 264.0;
        let mut ay = y + 30.0;
        for d in app.ai.applied.clone() {
            let w = cv.tw(&d, 15.0, false) + 32.0;
            if ax + w > 1656.0 {
                ax = 264.0;
                ay += 46.0;
            }
            let r = dr(ax, ay, w, 38.0);
            cv.fill(r, 19.0, with_alpha(pal.good, 0.20));
            cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, &d, 15.0, false, pal.text);
            ax += w + 10.0;
        }
    }

    // 还没有任何结果时：把当前车况摊开（这段会随 prompt 一起发给模型）
    if app.ai.say.is_none() && app.ai.err.is_none() && app.ai.applied.is_empty() && !app.ai.cfg_open {
        cv.text(264.0, 366.0, Align2::LEFT_CENTER, "当前车况（会一起发给模型）", 14.0, false, pal.text3);
        let s = state_summary(app);
        cv.wrap(264.0, 398.0, 1392.0, &s, 15.5, false, pal.text2);
    }

    // 配置区（endpoint / model / key）
    let cfg_btn = dr(1430.0, 200.0, 226.0, 42.0);
    let cresp2 = hit(ui, cv, cfg_btn, "ai_cfg_toggle");
    cv.fill(cfg_btn, 21.0, if cresp2.hovered() || app.ai.cfg_open { pal.card_hi } else { pal.chip_bg() });
    cv.text(cfg_btn.center().x, cfg_btn.center().y - 1.0, Align2::CENTER_CENTER, if app.ai.cfg_open { "收起配置" } else { "配置 API" }, 15.0, false, pal.text2);
    if cresp2.clicked() {
        app.ai.cfg_open = !app.ai.cfg_open;
    }
    let ready = app.ai.cfg.ready();
    cv.circle(1420.0, 268.0, 5.0, if ready { pal.good } else { pal.warn });
    if app.ai.cfg_open {
        let rows: [(&str, &str); 3] = [("接口地址", "base_url"), ("模型", "model"), ("API Key", "api_key")];
        for (i, (label, key)) in rows.iter().enumerate() {
            let ry = 520.0 + i as f32 * 74.0;
            cv.text(264.0, ry + 26.0, Align2::LEFT_CENTER, *label, 16.0, false, pal.text2);
            let fr = dr(430.0, ry, 1226.0, 54.0);
            cv.fill(fr, 26.0, with_alpha(Color32::WHITE, if pal.dark { 0.07 } else { 0.75 }));
            cv.stroke(fr, 26.0, with_alpha(Color32::WHITE, if pal.dark { 0.18 } else { 0.9 }), 1.0);
            let edit_sr = cv.sr(dr(452.0, ry + 8.0, 1180.0, 38.0));
            let mut val = match *key {
                "base_url" => app.ai.cfg.base_url.clone(),
                "model" => app.ai.cfg.model.clone(),
                _ => app.ai.cfg.api_key.clone(),
            };
            let password = *key == "api_key";
            let mut te = egui::TextEdit::singleline(&mut val).frame(egui::Frame::NONE).text_color(pal.text).font(cv.font(17.0, false));
            if password {
                te = te.password(true);
            }
            let resp = ui.put(edit_sr, te);
            if resp.changed() {
                match *key {
                    "base_url" => app.ai.cfg.base_url = val,
                    "model" => app.ai.cfg.model = val,
                    _ => app.ai.cfg.api_key = val,
                }
                app.save_prefs();
            }
        }
        cv.text(264.0, 772.0, Align2::LEFT_CENTER, "DeepSeek：https://api.deepseek.com/v1 ；OpenCode：https://opencode.ai/inference/openai/v1 或 …/go/openai/v1（Key 存本机 dlink.conf）", 14.0, false, pal.text3);
    }
}

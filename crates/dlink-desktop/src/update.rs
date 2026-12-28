//! 应用内「检查更新」：读 GitHub Release，比较版本号；有新版本时打开下载链接。
//!
//! - 版本号来自 `Cargo.toml`（`env!("CARGO_PKG_VERSION")`），构建短 sha 由 `build.rs` 注入。
//! - 车机直连 github.com 常被重置：下载地址自动套 `gh-proxy.com` 镜像，交给系统浏览器/下载器。
//! - 自更新：Android 通过 `launcher::open_url` 调起系统浏览器下载 APK，用户在通知栏点「安装」
//!   （应用内直接调 PackageInstaller 需要 FileProvider/content:// 授权，见 README「更新」）。

use super::app::App;
use std::sync::mpsc;

pub const REPO: &str = "1020911401/dlink-desktop";
pub const API_LATEST: &str = "https://api.github.com/repos/1020911401/dlink-desktop/releases/latest";
pub const GH_PROXY: &str = "https://gh-proxy.com/";

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
pub fn sha() -> &'static str {
    env!("DLINK_GIT_SHA")
}
/// `v0.1.0 (fbf4cce)` 一行
pub fn version_line() -> String {
    format!("v{} ({})", version(), sha())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub tag: String,
    pub notes: String,
    pub apk_url: String,
    pub html_url: String,
}

/// 解析 GitHub `releases/latest` 的 JSON（纯函数，单测）。
pub fn parse_release(json: &str) -> Result<Latest, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("返回不是 JSON：{e}"))?;
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "缺少 tag_name".to_string())?
        .to_string();
    let html_url = v.get("html_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let notes = v.get("body").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let apk_url = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter().find(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .map(|n| n.ends_with(".apk"))
                    .unwrap_or(false)
            })
        })
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    Ok(Latest { tag, notes, apk_url, html_url })
}

/// 版本号比较：`v0.2.0` > `0.1.0`；逐段比数字（缺的段按 0 补齐）。
pub fn is_newer(latest: &str, current: &str) -> bool {
    let a = parse_ver(latest);
    let b = parse_ver(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let (x, y) = (*a.get(i).unwrap_or(&0), *b.get(i).unwrap_or(&0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn parse_ver(s: &str) -> Vec<u32> {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .map(|x| x.parse().unwrap_or(0))
        .collect()
}

/// 新版本 APK 的下载地址：GitHub 直链自动套 gh-proxy 镜像（车机直连常被重置）。
pub fn download_url(l: &Latest) -> String {
    let src = if !l.apk_url.is_empty() {
        l.apk_url.clone()
    } else if !l.html_url.is_empty() {
        l.html_url.clone()
    } else {
        format!("https://github.com/{REPO}/releases/latest")
    };
    if src.starts_with("https://github.com/") {
        format!("{GH_PROXY}{src}")
    } else {
        src
    }
}

/// 联网查最新 Release：404（还没发过 Release）视为「没有发布版本」→ `Ok(None)`。
pub fn fetch_latest() -> Result<Option<Latest>, String> {
    let resp = match ureq::get(API_LATEST)
        .set("User-Agent", "dlink-desktop")
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(10))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(format!("请求失败：{e}")),
    };
    let body = resp.into_string().map_err(|e| format!("读响应失败：{e}"))?;
    parse_release(&body).map(Some)
}

// ---------------------------------------------------------------------------
// App 侧状态
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum UpdState {
    Idle,
    Checking,
    /// 已是最新（或没有任何 Release）
    Fresh(String),
    /// 有新版本
    Newer(Latest),
    Failed(String),
}

pub struct UpdateUi {
    pub state: UpdState,
    pub rx: Option<mpsc::Receiver<Result<Option<Latest>, String>>>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        Self { state: UpdState::Idle, rx: None }
    }
}

impl UpdateUi {
    /// 设置页状态行要显示的文字与颜色提示（第二项：true=成功/正常，false=出错）
    pub fn status_text(&self) -> (String, bool) {
        match &self.state {
            UpdState::Idle => (format!("当前版本 v{}", version()), true),
            UpdState::Checking => ("正在检查更新…".to_string(), true),
            UpdState::Fresh(tag) => (format!("已是最新版本（{tag}）"), true),
            UpdState::Newer(l) => (format!("发现新版本 {}，点「下载新版」", l.tag), false),
            UpdState::Failed(e) => (format!("检查失败：{e}"), false),
        }
    }
}

impl App {
    pub fn check_update(&mut self) {
        if self.upd.rx.is_some() {
            return;
        }
        self.upd.state = UpdState::Checking;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest());
        });
        self.upd.rx = Some(rx);
        self.toast("正在检查更新…");
    }

    /// 每帧调用：后台线程返回后切换状态（轻量，无锁）。
    pub fn poll_update(&mut self) {
        let Some(rx) = &self.upd.rx else { return };
        let got = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("检查线程异常退出".to_string()),
        };
        self.upd.rx = None;
        self.upd.state = match got {
            Err(e) => {
                self.toast("检查更新失败");
                UpdState::Failed(e)
            }
            Ok(None) => {
                self.toast("还没有发布版本");
                UpdState::Fresh("暂无 Release".to_string())
            }
            Ok(Some(l)) => {
                if is_newer(&l.tag, version()) {
                    self.toast(format!("发现新版本 {}", l.tag));
                    UpdState::Newer(l)
                } else {
                    self.toast("已是最新版本");
                    UpdState::Fresh(l.tag)
                }
            }
        };
    }

    /// 打开新版本下载（Android：系统浏览器/下载器；PC：打印链接并弹 toast）。
    pub fn open_update_download(&mut self) {
        let UpdState::Newer(l) = &self.upd.state else { return };
        let url = download_url(l);
        let opened = crate::launcher::open_url(&url);
        if opened {
            self.toast("已打开下载链接，下载完在通知栏点安装");
        } else {
            eprintln!("[dlink] update url: {url}");
            self.toast("PC 预览：链接已打印到控制台");
        }
    }
}

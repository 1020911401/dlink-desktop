//! 应用内「检查更新」：读 GitHub Release，比较版本号；有新版本时打开下载链接。
//!
//! - 版本号来自 `Cargo.toml`（`env!("CARGO_PKG_VERSION")`），构建短 sha 由 `build.rs` 注入。
//! - 车机直连 github.com 常被重置：下载地址自动套 `gh-proxy.com` 镜像，交给系统浏览器/下载器。
//! - 自动更新（应用内直接装）：Android 上下载 APK 到外部私有目录
//!   `/sdcard/Android/data/com.dlink.desktop/files/update.apk` → 经 bridge（shell 身份）
//!   发 `install <path>` → bridge 执行 `pm install -r <path>`；bridge 不在/失败时回退浏览器下载。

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
    // 优先取名字正好是 `dlink-desktop.apk` 的资产；否则取第一个 .apk。
    // （GitHub API 返回的 assets 顺序不保证；`dlink-desktop-home.apk` 按字母排会在前面，不能让它劫持更新）。
    let name = |a: &serde_json::Value| -> String {
        a.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string()
    };
    let apk_url = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| name(a) == "dlink-desktop.apk")
                .or_else(|| arr.iter().find(|a| name(a).ends_with(".apk")))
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
    /// 正在下载 APK 并经 bridge 安装
    Downloading,
    /// 已是最新（或没有任何 Release）
    Fresh(String),
    /// 有新版本
    Newer(Latest),
    Failed(String),
}

pub struct UpdateUi {
    pub state: UpdState,
    pub rx: Option<mpsc::Receiver<Result<Option<Latest>, String>>>,
    /// 应用内更新（下载 + bridge 安装）后台线程结果：Ok(msg) / Err(reason)
    pub dl_rx: Option<mpsc::Receiver<Result<String, String>>>,
    /// 正在下载的目标 tag（成功后写进状态文字）
    pub pending_tag: Option<String>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        Self { state: UpdState::Idle, rx: None, dl_rx: None, pending_tag: None }
    }
}

impl UpdateUi {
    /// 设置页状态行要显示的文字与颜色提示（第二项：true=成功/正常，false=出错）
    pub fn status_text(&self) -> (String, bool) {
        match &self.state {
            UpdState::Idle => (format!("当前版本 v{}", version()), true),
            UpdState::Checking => ("正在检查更新…".to_string(), true),
            UpdState::Downloading => ("正在下载并安装新版本…".to_string(), true),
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

    /// 每帧调用：后台线程返回后切换状态（轻量，无锁）。检查更新 + 应用内下载安装两条线。
    pub fn poll_update(&mut self) {
        if let Some(rx) = &self.upd.rx {
            match rx.try_recv() {
                Ok(got) => {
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
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.upd.rx = None;
                    self.upd.state = UpdState::Failed("检查线程异常退出".to_string());
                }
            }
        }
        if let Some(rx) = &self.upd.dl_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.upd.dl_rx = None;
                    let tag = self.upd.pending_tag.take().unwrap_or_default();
                    match res {
                        Ok(_) => {
                            self.upd.state = UpdState::Fresh(format!("已安装 {tag}"));
                            self.toast(format!("已更新到 {tag}，重新打开应用即生效"));
                        }
                        Err(e) => {
                            self.upd.state = UpdState::Failed(format!("更新失败：{e}"));
                            self.toast("更新失败（详见设置页提示）");
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.upd.dl_rx = None;
                }
            }
        }
    }

    /// 应用内更新：Android 下载 APK 到外部私有目录 → 让 bridge 执行 `pm install -r`；
    /// 拿不到目录时回退打开浏览器下载（旧行为）；PC 只打印链接。
    pub fn open_update_download(&mut self) {
        let UpdState::Newer(l) = &self.upd.state else { return };
        if self.upd.dl_rx.is_some() {
            return;
        }
        let url = download_url(l);
        let tag = l.tag.clone();
        let _ = &tag; // 非 Android 构建用不到（只打印链接）
        #[cfg(target_os = "android")]
        if let Some(dir) = crate::launcher::external_files_dir() {
            let dest = format!("{dir}/update.apk");
            let (tx, rx) = mpsc::channel();
            self.upd.dl_rx = Some(rx);
            self.upd.pending_tag = Some(tag.clone());
            self.upd.state = UpdState::Downloading;
            self.toast(format!("开始下载 {tag}…"));
            std::thread::spawn(move || {
                let _ = tx.send(download_and_install(&url, &dest));
            });
            return;
        }
        let opened = crate::launcher::open_url(&url);
        if opened {
            self.toast("已打开下载链接，下载完在通知栏点安装");
        } else {
            eprintln!("[dlink] update url: {url}");
            self.toast("PC 预览：链接已打印到控制台");
        }
    }
}

/// 让 bridge（shell 身份）执行 `pm install -r <path>`：app 自己是 u0_a* 没有 INSTALL_PACKAGES。
/// bridge 在 127.0.0.1:45678 收到 `install <path>` → `pm install -r` → 回 `ok` / `err …`。
pub fn bridge_install(path: &str) -> Result<String, String> {
    bridge_install_at(path, "127.0.0.1:45678")
}

/// 同上，指定 bridge 地址（测试用）
pub fn bridge_install_at(path: &str, addr: &str) -> Result<String, String> {
    use std::io::{BufRead, BufReader, Write};
    let addr: std::net::SocketAddr = addr.parse().map_err(|e| format!("{e}"))?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500))
        .map_err(|e| format!("连不上 bridge（{e}），先确认 bridge 在跑"))?;
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    s.write_all(format!("install {path}\n").as_bytes()).map_err(|e| format!("写 bridge 失败：{e}"))?;
    let _ = s.flush();
    let mut line = String::new();
    let mut r = BufReader::new(s);
    let n = r.read_line(&mut line).map_err(|e| format!("等安装结果失败：{e}"))?;
    let line = line.trim();
    if n == 0 {
        return Err("bridge 无回应".to_string());
    }
    if line == "ok" {
        Ok("ok".to_string())
    } else {
        Err(line.trim_start_matches("err").trim().to_string())
    }
}

/// 下载 APK 到 `dest`（app 外部私有目录，shell 可读）→ 交给 bridge 安装。
#[cfg(target_os = "android")]
fn download_and_install(url: &str, dest: &str) -> Result<String, String> {
    let _ = std::fs::remove_file(dest);
    let resp = ureq::get(url)
        .set("User-Agent", "dlink-desktop")
        .timeout(std::time::Duration::from_secs(180))
        .call()
        .map_err(|e| format!("下载失败：{e}"))?;
    let mut f = std::fs::File::create(dest).map_err(|e| format!("建文件失败：{e}"))?;
    std::io::copy(&mut resp.into_reader(), &mut f).map_err(|e| format!("写文件失败：{e}"))?;
    drop(f);
    let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    if len < 1_000_000 {
        return Err(format!("下载文件太小（{len} B）"));
    }
    bridge_install(dest)
}

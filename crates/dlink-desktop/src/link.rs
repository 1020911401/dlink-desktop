//! 应用内直连车机数据：在 app 进程里直接执行 `service call autoservice`（不经 dlink-bridge / adb）。
//!
//! 权限现实：app UID（u0_aXXX）调 `autoservice` 在多数 DiLink 固件上会被拒（`BYDAUTO_*_GET` 是
//! signature 级权限，或 SELinux 不允许 app 执行 `service`）。所以这里只负责「试一次 + 给明确结论」，
//! 失败时提示改用车机桥（`dlink-bridge`，shell 身份，手机/电脑脚本已备）。

use super::app::{build_source, App, SourceKind};
use dlink_signals::byd::{detect_protocol, signals_for, Protocol, Shell};
use std::sync::mpsc;

#[derive(Clone, Debug, PartialEq)]
pub struct LinkProbe {
    pub ok: bool,
    pub soc: Option<f32>,
    pub protocol: Option<Protocol>,
    pub msg: String,
}

/// 用给定 shell（默认 = 本进程直接跑）探测一次电量信号，检查能否读到合理值。
pub fn probe_with(shell: &Shell) -> LinkProbe {
    let proto = detect_protocol(shell);
    let p = proto.unwrap_or(Protocol::Can);
    let Some(sig) = signals_for(p).into_iter().find(|s| s.id == "soc") else {
        return LinkProbe { ok: false, soc: None, protocol: proto, msg: "内置地址表缺 SOC".into() };
    };
    match shell.read_value(&sig) {
        Some(v) if (0.0..=100.0).contains(&v) => LinkProbe {
            ok: true,
            soc: Some(v),
            protocol: proto,
            msg: format!("直连成功：SOC {:.0}%（{}）", v, p.as_str()),
        },
        Some(v) => LinkProbe {
            ok: false,
            soc: None,
            protocol: proto,
            msg: format!("直连返回异常值 {:.1}（{}），地址表可能不匹配", v, p.as_str()),
        },
        None => LinkProbe {
            ok: false,
            soc: None,
            protocol: proto,
            msg: "应用内 service call 读不到数据（权限被拒或地址不符）→ 改用车机桥：手机/电脑脚本起 dlink-bridge 后再点「车机信号」".into(),
        },
    }
}

pub fn probe_local() -> LinkProbe {
    probe_with(&Shell::local())
}

#[derive(Default)]
pub struct LinkUi {
    pub busy: bool,
    /// 最近一次直连结果（文字, 是否成功）——显示在设置页「数据源」卡片里
    pub result: Option<(String, bool)>,
    pub rx: Option<mpsc::Receiver<LinkProbe>>,
}

impl App {
    /// 设置页「应用内直连」按钮：在 app 进程里直接试一次 `service call autoservice`
    pub fn direct_connect(&mut self) {
        self.direct_connect_with(Shell::local());
    }

    /// 同 `direct_connect`，可注入 shell（测试用假的 `service` 脚本）
    pub fn direct_connect_with(&mut self, shell: Shell) {
        if self.link.busy {
            return;
        }
        self.link.busy = true;
        self.link.result = Some(("正在应用内执行 service call …".into(), true));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(probe_with(&shell));
        });
        self.link.rx = Some(rx);
    }

    /// 每帧调用：后台探测返回后切源 / 给结论。
    pub fn poll_link(&mut self) {
        let Some(rx) = &self.link.rx else { return };
        let got = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => LinkProbe { ok: false, soc: None, protocol: None, msg: "探测线程异常退出".into() },
        };
        self.link.rx = None;
        self.link.busy = false;
        self.link.result = Some((got.msg.clone(), got.ok));
        if got.ok {
            let cfg = SourceKind::OnDevice { protocol: got.protocol };
            self.live_cfg = Some(cfg.clone());
            self.src = build_source(&cfg, 0.0);
            self.v = self.src.poll(0.016);
            self.source_label = self.src.source_name();
            self.disp_soc = self.v.soc;
            self.disp_range = self.v.range_km;
            self.apps_opened = None;
            self.toast("已直连车机信号（应用内 service call）");
        } else {
            self.toast("应用内直连失败，请用车机桥（dlink-bridge）");
        }
    }
}

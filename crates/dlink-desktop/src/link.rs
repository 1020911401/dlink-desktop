//! 应用内直连车机数据：在 app 进程里直接执行 `service call autoservice`（不经 dlink-bridge / adb）。
//!
//! 权限现实：app UID（u0_aXXX）调 `autoservice` 在多数 DiLink 固件上会被拒（`BYDAUTO_*_GET` 是
//! signature 级权限，或 SELinux 不允许 app 执行 `service`）。所以这里只负责「试一次 + 给明确结论」，
//! 失败时提示改用车机桥（`dlink-bridge`，shell 身份，手机/电脑脚本已备）。

use super::app::{build_source, App, SourceKind};
use crate::theme::{self, with_alpha};
use eframe::egui::{Align2, Color32};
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
    /// 权限引导弹层是否打开
    pub guide_open: bool,
    /// 系统开关快照：Some(Some(true/false)) / Some(None)=读不到 / None=还没检测
    pub adb: Option<Option<bool>>,
    pub wifi_adb: Option<Option<bool>>,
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

/// 打开「权限引导」弹层并刷新系统开关状态（USB 调试 / 无线调试）
impl App {
    pub fn open_guide(&mut self) {
        self.link.guide_open = true;
        self.refresh_guide_state();
    }
    pub fn refresh_guide_state(&mut self) {
        self.link.adb = Some(super::launcher::adb_enabled());
        self.link.wifi_adb = Some(super::launcher::wireless_adb_enabled());
    }
}

fn state_text(v: Option<Option<bool>>) -> (String, bool, bool) {
    // (文案, 是否已开, 是否已知)
    match v {
        None => ("未检测".into(), false, false),
        Some(Some(true)) => ("已开启".into(), true, true),
        Some(Some(false)) => ("未开启".into(), false, true),
        Some(None) => ("读不到（旧系统）".into(), false, false),
    }
}

/// 「连接车机数据 · 权限引导」弹层：告诉用户在车机上开什么、给一个直达系统设置页的按钮。
pub fn guide_panel(ui: &mut egui::Ui, cv: &crate::theme::Cv, app: &mut App) {
    use crate::theme::{dr, hit, mix};
    let pal = cv.pal;
    let scrim = dr(0.0, 0.0, 1920.0, 1080.0);
    cv.fill(scrim, 0.0, Color32::from_black_alpha(0x66));
    let panel = dr(430.0, 150.0, 1060.0, 760.0);
    let outside = hit(ui, cv, scrim, "guide_scrim");
    if outside.clicked() {
        if let Some(p) = outside.interact_pointer_pos() {
            if !cv.sr(panel).contains(p) {
                app.link.guide_open = false;
                return;
            }
        }
    }
    cv.shadow(panel, 36.0);
    cv.fill(panel, 36.0, pal.sheet());
    cv.stroke(panel, 36.0, with_alpha(Color32::WHITE, if pal.dark { 0.22 } else { 0.9 }), 1.0);
    cv.text(474.0, 200.0, Align2::LEFT_CENTER, "连接车机数据 · 权限引导", 25.0, true, pal.text);
    cv.text_fit(474.0, 234.0, Align2::LEFT_CENTER, "普通应用 UID 拿不到比亚迪 BYDAUTO 签名权限，读车况需要由 shell 身份的 dlink-bridge 代读", 14.5, false, pal.text3, 900.0);

    // 状态 chips
    let (adb_txt, adb_on, _) = state_text(app.link.adb);
    let (wifi_txt, wifi_on, _) = state_text(app.link.wifi_adb);
    let _ = cv.chip(474.0, 262.0, 40.0, &format!("USB 调试：{adb_txt}"), 15.0, if adb_on { pal.good } else { pal.warn }, false);
    let _ = cv.chip(820.0, 262.0, 40.0, &format!("无线调试：{wifi_txt}"), 15.0, if wifi_on { pal.good } else { pal.text2 }, false);

    // 步骤
    let steps: [(&str, &str); 4] = [
        ("1", "打开开发者选项：系统 设置 → 关于车机/版本 → 连续点版本号 7 次（或点下方按钮直达）"),
        ("2", "在开发者选项里打开「USB 调试」；有「无线调试」的固件也一起打开"),
        ("3", "手机 Termux（或电脑）连上后跑一次脚本：sh phone_install_car.sh —— 它会 adb 连车机、安装本 APK 并以 shell 身份启动 dlink-bridge"),
        ("4", "回到这里点「车机信号」；桌面右上角变成「车桥 · CAN · 本机」绿点即成功（也可先点「应用内直连」试能否免桥直读）"),
    ];
    for (i, (n, text)) in steps.iter().enumerate() {
        let y = 330.0 + i as f32 * 82.0;
        cv.circle(492.0, y + 14.0, 15.0, with_alpha(pal.accent, 0.9));
        cv.text(492.0, y + 13.0, Align2::CENTER_CENTER, n, 15.0, true, Color32::WHITE);
        cv.wrap(522.0, y, 900.0, text, 16.0, false, pal.text);
    }

    cv.text_fit(474.0, 674.0, Align2::LEFT_CENTER, "为什么不能一键授权：BYDAUTO_*_GET 是 BYD 签名级权限，只有系统/签名应用能拿；shell（adb）身份可读但需要上面第 2、3 步。", 13.5, false, pal.text3, 970.0);
    cv.text_fit(474.0, 702.0, Align2::LEFT_CENTER, "另：在 设置 → 默认应用 → 主屏幕 里选本应用（HOME 变体）后原生桌面不再启动；BYD 自带的底部控制条是系统窗口，第三方桌面无法隐藏。", 13.5, false, pal.text3, 970.0);

    // 按钮行
    let btns: [(&str, f32, f32); 4] = [
        ("打开开发者选项", 474.0, 176.0),
        ("本应用详情", 664.0, 150.0),
        ("重新检测", 828.0, 132.0),
        ("关闭", 1310.0, 132.0),
    ];
    for (label, x, w) in btns {
        let r = dr(x, 734.0, w, 54.0);
        let resp = hit(ui, cv, r, ("guide_btn", label));
        let hn = theme::anim_bool(cv, resp.id.with("h"), resp.hovered(), 0.12);
        let primary = label == "打开开发者选项";
        cv.fill(r, 27.0, if primary { mix(pal.accent, Color32::WHITE, 0.14 * hn) } else { mix(pal.chip_bg(), pal.card_hi, hn) });
        if !primary {
            cv.stroke(r, 27.0, pal.card_stroke, 1.0);
        }
        cv.text(r.center().x, r.center().y - 1.0, Align2::CENTER_CENTER, label, 16.0, primary, if primary { Color32::WHITE } else { pal.text });
        if resp.clicked() {
            match label {
                "打开开发者选项" => {
                    let ok = crate::launcher::open_developer_settings();
                    app.toast(if ok { "已打开开发者选项" } else { "PC 预览：请在车机上手动进入 设置→开发者选项" });
                }
                "本应用详情" => {
                    let ok = crate::launcher::open_app_details();
                    app.toast(if ok { "已打开本应用详情" } else { "PC 预览：无系统设置页" });
                }
                "重新检测" => app.refresh_guide_state(),
                _ => app.link.guide_open = false,
            }
        }
    }
}

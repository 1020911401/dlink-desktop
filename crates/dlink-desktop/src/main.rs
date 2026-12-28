//! Desktop entry point (Windows / Linux). The UI code lives in `lib.rs` so the
//! same crate also builds as an Android NativeActivity library.

use dlink_desktop::app::{Opts, SourceKind};
use dlink_desktop::theme::ThemeMode;
use dlink_signals::byd;

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn parse_page(s: &str) -> usize {
    match s.to_ascii_lowercase().as_str() {
        "0" | "home" | "desktop" => 0,
        "1" | "vehicle" | "car" => 1,
        "2" | "apps" | "app" | "all" => 2,
        "3" | "settings" | "setting" | "set" => 3,
        _ => 0,
    }
}

fn parse_theme(s: &str) -> ThemeMode {
    match s.to_ascii_lowercase().as_str() {
        "dark" | "night" | "深色" => ThemeMode::Dark,
        "light" | "day" | "浅色" => ThemeMode::Light,
        _ => ThemeMode::Auto,
    }
}

fn print_signals() {
    println!("BYD DiLink 信号地址表（来源于公开的实车抓包研究，需在车机上用 dlink-probe 验证）\n");
    for p in [byd::Protocol::Can, byd::Protocol::CanFd] {
        println!("== {} ==", p.as_str());
        for s in byd::signals_for(p) {
            println!(
                "  {:<28} {:<8} dev={:<5} fid=0x{:08X} ({}) tx={}  {}",
                s.name, s.id, s.dev, s.fid, s.fid, s.tx(), s.unit
            );
        }
        println!();
    }
    println!("示例: service call autoservice 7 i32 1014 i32 1246777400   # CANFD SOC");
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if flag(&args, "--version") || flag(&args, "-V") {
        println!("dlink-desktop {} ({})", env!("CARGO_PKG_VERSION"), env!("DLINK_GIT_SHA"));
        return Ok(());
    }
    if flag(&args, "--help") || flag(&args, "-h") {
        println!(
            "dlink-desktop [--source mock|device|adb] [--serial S] [--protocol can|canfd]\n\
             \x20             [--page home|vehicle|apps] [--theme dark|light|auto] [--at HH:MM]\n\
             \x20             [--sim SECONDS] [--shot PATH] [--shot-wait FRAMES] [--size WxH]\n\
             \x20             [--fullscreen] [--max-seconds N] [--list-signals]"
        );
        return Ok(());
    }
    if flag(&args, "--check-update") {
        match dlink_desktop::update::fetch_latest() {
            Ok(Some(l)) => {
                let newer = dlink_desktop::update::is_newer(&l.tag, dlink_desktop::update::version());
                println!("latest={} newer={} url={}", l.tag, newer, dlink_desktop::update::download_url(&l));
            }
            Ok(None) => println!("no releases yet"),
            Err(e) => {
                eprintln!("check failed: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if flag(&args, "--list-signals") {
        print_signals();
        return Ok(());
    }

    let protocol = value(&args, "--protocol").and_then(|p| byd::Protocol::parse(&p));
    let source = match value(&args, "--source").unwrap_or_else(|| "mock".into()).as_str() {
        "adb" => SourceKind::Adb { serial: value(&args, "--serial"), protocol },
        "device" | "local" => SourceKind::OnDevice { protocol },
        "bridge" => SourceKind::Bridge { addr: value(&args, "--bridge") },
        _ => SourceKind::Mock,
    };
    let (w, h) = value(&args, "--size")
        .and_then(|s| {
            let mut it = s.split(|c| c == 'x' || c == 'X');
            Some((it.next()?.parse::<f32>().ok()?, it.next()?.parse::<f32>().ok()?))
        })
        .unwrap_or((1920.0, 1080.0));
    let clock = value(&args, "--at").and_then(|s| {
        let mut it = s.split(':');
        let hh: u32 = it.next()?.parse().ok()?;
        let mm: u32 = it.next()?.parse().ok()?;
        Some((hh, mm))
    });
    let shot = value(&args, "--shot").map(|p| (p, value(&args, "--shot-wait").and_then(|v| v.parse().ok()).unwrap_or(10)));
    let sim_seconds = value(&args, "--sim").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let max_seconds = value(&args, "--max-seconds").and_then(|v| v.parse().ok());

    let opts = Opts {
        source,
        page: value(&args, "--page").map(|p| parse_page(&p)).unwrap_or(0),
        theme: value(&args, "--theme").map(|t| parse_theme(&t)).unwrap_or(ThemeMode::Dark),
        clock,
        shot,
        sim_seconds,
        size: (w, h),
        max_seconds,
        fullscreen: flag(&args, "--fullscreen"),
    };
    dlink_desktop::launch(opts, None)
}

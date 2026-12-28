//! DiLink 5.0 style desktop for BYD Song Pro 2022 — Rust + egui.
//!
//! Library crate so the same code builds:
//! * Windows/Linux desktop binary (`src/main.rs`)
//! * Android `libdlink_desktop.so` for `android.app.NativeActivity` (feature `android`)

pub mod acpanel;
pub mod app;
pub mod apps;
pub mod launcher;
pub mod settings;
pub mod ai;
pub mod chrome;
pub mod home;
pub mod theme;
pub mod update;
pub mod vehicle;

use app::{App, Opts};

/// Android entry point (winit `android-native-activity`): launched by
/// `android.app.NativeActivity` from our APK, runs on the UI thread with an
/// Android looper attached.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    let opts = Opts {
        source: app::SourceKind::Bridge { addr: None },
        page: 0,
        theme: theme::ThemeMode::Dark,
        clock: None,
        shot: None,
        sim_seconds: 0.0,
        size: (1920.0, 1080.0),
        max_seconds: None,
        fullscreen: true,
    };
    if let Err(e) = launch(opts, Some(android_app)) {
        eprintln!("[dlink] android launch failed: {e}");
    }
}

#[cfg(target_os = "android")]
type AppHandle = winit::platform::android::activity::AndroidApp;
#[cfg(not(target_os = "android"))]
type AppHandle = ();

/// Run the desktop with the given options.
pub fn launch(opts: Opts, android_app: Option<AppHandle>) -> eframe::Result<()> {
    let (w, h) = opts.size;
    let fullscreen = opts.fullscreen;
    #[allow(unused_mut)]
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([w, h])
        .with_min_inner_size([960.0, 540.0])
        .with_title("DiLink 5.0 Desktop · 宋 Pro 2022");
    #[cfg(not(target_os = "android"))]
    {
        viewport = viewport.with_fullscreen(fullscreen);
    }
    #[cfg(target_os = "android")]
    let _ = fullscreen;

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        #[cfg(target_os = "android")]
        android_app,
        ..Default::default()
    };
    #[cfg(not(target_os = "android"))]
    let _ = android_app;

    eprintln!(
        "[dlink] start source={:?} page={} theme={:?}",
        opts.source, opts.page, opts.theme
    );
    eframe::run_native(
        "DiLink 5.0 Desktop",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, opts)))),
    )
}

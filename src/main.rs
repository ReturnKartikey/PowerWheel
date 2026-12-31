#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use powerwheel_rs::app::PowerWheelApp;
use powerwheel_rs::platform::ipc;
use powerwheel_rs::settings::AppSettings;
use powerwheel_rs::updater;
use std::sync::{mpsc, Arc, RwLock};

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes)
        .ok()?
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".into()
        };
        updater::log_error("panic", &format!("at={loc} msg={msg}"));
    }));

    let args: Vec<String> = std::env::args().collect();
    let Some(_instance_guard) = ipc::acquire_single_instance(&args) else {
        // Forwarded args to the already-running instance.
        return Ok(());
    };

    let (ipc_tx, ipc_rx) = mpsc::channel();
    ipc::start_ipc_server(ipc_tx);

    updater::log_info(
        "boot",
        &format!(
            "PowerWheel RS v{} starting (100% pure Rust, eframe 0.38 / wgpu 30)",
            env!("CARGO_PKG_VERSION")
        ),
    );

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("powerwheel-rt")
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            updater::log_error("boot", &format!("failed to build tokio runtime: {e}"));
            return Ok(());
        }
    };
    let rt_handle = rt.handle().clone();

    let settings = Arc::new(RwLock::new(AppSettings::load()));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("PowerWheel RS")
        .with_inner_size([1120.0, 700.0])
        .with_min_inner_size([640.0, 480.0])
        .with_decorations(false)
        .with_resizable(true);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let res = eframe::run_native(
        "PowerWheel RS",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(PowerWheelApp::new(
                cc,
                rt_handle,
                settings,
                args,
                ipc_rx,
            )))
        }),
    );

    drop(rt);
    res
}

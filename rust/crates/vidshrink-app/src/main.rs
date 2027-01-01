#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bench;
mod convert;
mod core_bridges;
mod editor;
mod gestures;
mod i18n;
mod instance;
mod mpris_bridge;
mod playlist;
mod playlists_ui;
mod recorder;
mod recorder_helpers;
mod recorder_targets;
mod shortcuts_ui;
mod shrink;
mod storage;
mod subtitles_ui;
mod update_ui;

use app::VidShrinkApp;
use bench::BenchConfig;
use gpui::{
    App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

fn run_startup_hooks() -> bool {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe()
            && let Some(app_dir) = exe.parent()
        {
            let raw_args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
            if matches!(
                vidshrink_update::launch::hand_over(app_dir, &raw_args),
                Ok(true)
            ) {
                return true;
            }
            vidshrink_setup::legacy::on_start(app_dir);
        }
    }
    false
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bench_config = BenchConfig::from_args(&args);
    if bench_config.is_none() && run_startup_hooks() {
        return;
    }
    if bench_config.is_none() {
        vidshrink_ffmpeg::leftovers::cleanup();
    }
    let (initial_targets, instance_bridge) = if bench_config.is_some() {
        (Vec::new(), None)
    } else {
        match instance::startup(&args, &storage::app_data_dir()) {
            instance::StartupDecision::Forwarded => return,
            instance::StartupDecision::Launch {
                initial_targets,
                bridge,
            } => (initial_targets, Some(*bridge)),
        }
    };

    let bridge_slot = std::sync::Mutex::new(instance_bridge);
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.0), px(880.0)), cx);
            let bridge = bridge_slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Maximized(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("VidShrink Player".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    window_min_size: Some(size(px(960.0), px(620.0))),
                    ..Default::default()
                },
                move |window, cx| {
                    let targets = initial_targets.clone();
                    let bench = bench_config.clone();
                    cx.new(|cx| VidShrinkApp::new(targets, bench, bridge, window, cx))
                },
            );
            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    eprintln!("VidShrink Player penceresi açılamadı: {err}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

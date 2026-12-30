#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bench;
mod convert;
mod editor;
mod gestures;
mod i18n;
mod i18n_fallback;
mod playlist;
mod shrink;
mod storage;
mod update_ui;

use app::VidShrinkApp;
use bench::BenchConfig;
use gpui::{
    App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use std::path::PathBuf;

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
    let initial_media = if bench_config.is_some() {
        None
    } else {
        args.get(1)
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
    };

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.0), px(880.0)), cx);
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
                    let media = initial_media.clone();
                    let bench = bench_config.clone();
                    cx.new(|cx| VidShrinkApp::new(media, bench, window, cx))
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

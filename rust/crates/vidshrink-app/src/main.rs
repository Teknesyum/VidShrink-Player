mod app;

use app::VidShrinkApp;
use gpui::{
    App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.0), px(880.0)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Maximized(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("VidShrink Player v2 (Rust + GPUI)".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    window_min_size: Some(size(px(960.0), px(620.0))),
                    ..Default::default()
                },
                |_, cx| cx.new(VidShrinkApp::new),
            );
            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    eprintln!("failed to open VidShrink Player window: {err}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

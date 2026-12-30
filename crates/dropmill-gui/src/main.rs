#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod settings;
mod state;
#[cfg(all(test, feature = "test-support"))]
mod tests;
mod theme;
mod ui;

use app::Mill;
use gpui_kit::{AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1120.), px(760.)),
                    cx,
                ))),
                window_min_size: Some(size(px(790.), px(520.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("DropMill".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let open = gpui_kit::open_window(opts, cx, |window, cx| {
                let entity = cx.new(|cx| Mill::new(window, cx));
                let weak = entity.downgrade();
                window.on_window_should_close(cx, move |w, cx| {
                    weak.upgrade()
                        .is_none_or(|app| app.update(cx, |app, cx| app.request_exit(w, cx)))
                });
                entity
            });
            cx.spawn(async move |_| {
                if let Err(err) = open.await {
                    tracing::error!("{err:#}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}

mod app;
mod browse;
mod language;
mod logging;
mod platform;
mod review;
mod terminal;
mod workspace;

fn main() {
    logging::init();
    log::info!("Vibe Control Room {} starting", env!("CARGO_PKG_VERSION"));
    gpui_kit::application()
        .with_assets(app::assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::sync_system_appearance(None, cx);
            app::init(cx);
            app::open_main_window(cx);
            cx.on_app_quit(|_| {
                language::kill_all_server_groups();
                async {}
            })
            .detach();
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
        });
}

mod app;
mod browse;
mod config;
mod language;
mod logging;
mod platform;
mod projects;
mod review;
mod terminal;

fn main() {
    logging::init();
    log::info!("RAD {} starting", env!("CARGO_PKG_VERSION"));
    gpui_kit::application()
        .with_assets(app::assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            // First: turns an old language-settings.json into config.json before anyone reads it.
            // Notes about the file appear when the window becomes active and reloads it.
            let (config, _) = config::load(
                &projects::persistence::config_dir(),
                &projects::persistence::data_dir(),
            );
            cx.set_global(config::CommitMessage(config.commit_message.clone()));
            let (theme, _) = config::UiTheme::new(&config.theme);
            let appearance = theme.appearance;
            cx.set_global(theme);
            config::apply_appearance(appearance, None, cx);
            config::install_kit_themes(cx);
            config::apply_code_font(&config.theme.code_font, cx);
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

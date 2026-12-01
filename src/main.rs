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
            // Notes about the file appear when the window becomes active and reloads it.
            let dir = projects::persistence::config_dir();
            let (config, _) = config::load(&dir);
            cx.set_global(config::CommitMessage(config.commit_message.clone()));
            cx.set_global(config::ShellCommands(config.shell_commands.clone()));
            cx.set_global(config::CompactFolders(config.compact_folders));
            cx.set_global(config::ShowAgents {
                claude: config.show_claude,
                codex: config.show_codex,
            });
            let (theme, _) = config::UiTheme::load(&dir, &config.theme);
            config::apply_theme(&theme, cx);
            cx.set_global(theme);
            config::apply_code_font(&config.code_font, cx);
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

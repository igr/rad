use gpui_kit::AppContext as _;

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
                opencode: config.show_opencode,
            });
            let (theme, _) = config::UiTheme::load(&dir, &config.theme);
            config::apply_theme(&theme, cx);
            cx.set_global(theme);
            config::apply_code_font(&config.code_font, cx);
            let projects = cx.new(projects::shared::Projects::load);
            let language = cx.new(|cx| language::LanguageManager::new(projects.clone(), cx));
            cx.set_global(projects::shared::AppProjects(projects));
            cx.set_global(language::AppLanguage(language));
            app::init(cx);
            app::windows::open_saved(cx);
            cx.on_app_quit(|cx| {
                app::windows::on_app_quit(cx);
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

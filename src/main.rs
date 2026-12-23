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
            cx.set_global(config::ShowHexColors(config.show_hex_colors));
            cx.set_global(config::TrimEditedLines(config.trim_edited_lines));
            cx.set_global(config::SoftWrap(config.soft_wrap));
            cx.set_global(config.tree);
            cx.set_global(config.agents.clone());
            let (theme, _) = config::UiTheme::load(&dir, &config.theme);
            config::apply_theme(&theme, cx);
            cx.set_global(theme);
            config::apply_code_font(&config.code_font, cx);
            let projects = cx.new(|cx| projects::shared::Projects::load(dir, cx));
            projects.update(cx, |p, cx| p.read_login_env(cx));
            let data_dir = projects::persistence::data_dir();
            let language =
                cx.new(|cx| language::LanguageManager::new(projects.clone(), &data_dir, cx));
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

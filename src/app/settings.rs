//! The Language Settings dialog (recovery: choose an executable or runtime) and the Agent
//! Settings dialog.

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _,
    button::Button,
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputEvent, InputState},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::config::{AgentSettings, Agents};
use crate::language::LanguageManager;
use crate::language::launch::{JDT_MIN_JAVA, java_major};
use crate::language::settings::{LanguageSettings, ServerCommand, resolve};
use crate::platform;
use crate::projects::session::Session;
use crate::terminal::history::Agent;

fn input(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    placeholder: &'static str,
) -> Entity<InputState> {
    let value = value.to_string();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

fn choose_file(target: Entity<InputState>, window: &mut Window, cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: true,
        multiple: false,
        prompt: Some("Choose".into()),
    });
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.first()
            {
                let value = p.display().to_string();
                let _ = cx
                    .update(|window, cx| target.update(cx, |i, cx| i.set_value(value, window, cx)));
            }
        })
        .detach();
}

pub struct LanguageSettingsView {
    language: Entity<LanguageManager>,
    session: Entity<Session>,
    java_cmd: Entity<InputState>,
    java_home: Entity<InputState>,
    kotlin_cmd: Entity<InputState>,
    kotlin_home: Entity<InputState>,
    typescript_cmd: Entity<InputState>,
    rust_cmd: Entity<InputState>,
    error: Option<String>,
    /// Newest Java 25+ found in the background (`None` while looking).
    auto_java: Option<Option<PathBuf>>,
    java_status: (String, bool),
    java_runtime: (String, bool),
    kotlin_status: (String, bool),
    typescript_status: (String, bool),
    rust_status: (String, bool),
    _probe: Task<()>,
    _subs: Vec<Subscription>,
}

impl LanguageSettingsView {
    pub fn new(
        language: Entity<LanguageManager>,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // From the file, not the copy loaded at startup: it may have been edited since.
        let (s, _) = LanguageSettings::load(&session.read(cx).config_dir);
        let home = |h: &Option<PathBuf>| {
            h.as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        };
        let java_cmd = input(window, cx, &s.java.command, "jdtls");
        let java_home = input(
            window,
            cx,
            &home(&s.java.java_home),
            "automatic: newest Java 25+",
        );
        let kotlin_cmd = input(window, cx, &s.kotlin.command, "kotlin-lsp");
        let kotlin_home = input(
            window,
            cx,
            &home(&s.kotlin.java_home),
            "optional: JDK for Gradle import",
        );
        let typescript_cmd = input(window, cx, &s.typescript.command, "tsc");
        let rust_cmd = input(window, cx, &s.rust.command, "rust-analyzer");
        // Status is recomputed on edits only; never by running processes during render.
        let fields = [
            &java_cmd,
            &java_home,
            &kotlin_cmd,
            &kotlin_home,
            &typescript_cmd,
            &rust_cmd,
        ];
        let subs = fields
            .into_iter()
            .map(|i| {
                cx.subscribe(i, |this: &mut Self, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.recompute(cx);
                    }
                })
            })
            .collect();
        let probe = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let found = cx
                .background_spawn(
                    async move { crate::language::launch::find_java_home(JDT_MIN_JAVA) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.auto_java = Some(found);
                this.recompute(cx);
            });
        });
        let mut this = Self {
            language,
            session,
            java_cmd,
            java_home,
            kotlin_cmd,
            kotlin_home,
            typescript_cmd,
            rust_cmd,
            error: None,
            auto_java: None,
            java_status: (String::new(), true),
            java_runtime: (String::new(), true),
            kotlin_status: (String::new(), true),
            typescript_status: (String::new(), true),
            rust_status: (String::new(), true),
            _probe: probe,
            _subs: subs,
        };
        this.recompute(cx);
        this
    }

    fn recompute(&mut self, cx: &mut Context<Self>) {
        let s = self.read(cx);
        let dirs = self
            .session
            .read(cx)
            .login_env(cx)
            .as_deref()
            .map(|e| e.path_dirs())
            .unwrap_or_else(|| platform::LoginEnvironment::default().path_dirs());
        let status = |cmd: &ServerCommand| match resolve(cmd, &dirs) {
            Ok(p) => (format!("Found: {}", platform::tilde(&p)), true),
            Err(e) => (e, false),
        };
        self.java_status = status(&s.java);
        self.kotlin_status = status(&s.kotlin);
        self.typescript_status = status(&s.typescript);
        self.rust_status = status(&s.rust);
        self.java_runtime = match &s.java.java_home {
            None => match &self.auto_java {
                None => ("Looking for Java 25 or newer…".into(), true),
                Some(Some(h)) => (format!("Automatic: {}", platform::tilde(h)), true),
                Some(None) => (
                    format!("No Java {JDT_MIN_JAVA}+ found. Install one or enter its home."),
                    false,
                ),
            },
            Some(h) => match java_major(h) {
                Some(m) if m >= JDT_MIN_JAVA => (format!("Java {m}"), true),
                Some(m) => (
                    format!("Java {m}: JDT LS needs {JDT_MIN_JAVA} or newer"),
                    false,
                ),
                None => ("Not a JDK home (no release file)".into(), false),
            },
        };
        cx.notify();
    }

    /// The fields of the dialog. `args` are not edited here and stay as in config.json.
    fn read(&self, cx: &App) -> LanguageSettings {
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let opt =
            |i: &Entity<InputState>| Some(text(i)).filter(|s| !s.is_empty()).map(PathBuf::from);
        LanguageSettings {
            java: ServerCommand {
                command: text(&self.java_cmd),
                args: Vec::new(),
                java_home: opt(&self.java_home),
            },
            kotlin: ServerCommand {
                command: text(&self.kotlin_cmd),
                args: Vec::new(),
                java_home: opt(&self.kotlin_home),
            },
            typescript: ServerCommand {
                command: text(&self.typescript_cmd),
                ..ServerCommand::default()
            },
            rust: ServerCommand {
                command: text(&self.rust_cmd),
                ..ServerCommand::default()
            },
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let fields = self.read(cx);
        let change = move |s: &mut LanguageSettings| {
            s.java.command = fields.java.command;
            s.java.java_home = fields.java.java_home;
            s.kotlin.command = fields.kotlin.command;
            s.kotlin.java_home = fields.kotlin.java_home;
            s.typescript.command = fields.typescript.command;
            s.rust.command = fields.rust.command;
        };
        match self
            .language
            .update(cx, |l, cx| l.update_settings(change, cx))
        {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                false
            }
        }
    }
}

impl Render for LanguageSettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let row = |label: &'static str,
                   field: &Entity<InputState>,
                   (note, ok): (String, bool),
                   id: &'static str| {
            let target = field.clone();
            h_flex()
                .gap_2()
                .items_start()
                .child(div().w(px(170.)).pt_1().child(Label::new(label).text_sm()))
                .child(
                    v_flex()
                        .flex_1()
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_1()
                                .child(div().flex_1().child(Input::new(field).small()))
                                .child(Button::new(id).small().label("Choose…").on_click(
                                    move |_, window, cx| choose_file(target.clone(), window, cx),
                                )),
                        )
                        .when(!note.is_empty(), |v| {
                            v.child(Label::new(note).text_xs().text_color(if ok {
                                muted
                            } else {
                                danger
                            }))
                        }),
                )
        };
        let group = |language: &'static str, rows: Vec<Div>| {
            v_flex()
                .gap_2()
                .child(Label::new(language).font_semibold())
                .children(rows)
        };
        v_flex()
            .gap_4()
            .w(px(560.))
            .child(group(
                "Java",
                vec![
                    row("JDT LS executable", &self.java_cmd, self.java_status.clone(), "choose-jdtls"),
                    row("Java runtime for JDT LS", &self.java_home, self.java_runtime.clone(), "choose-java-home"),
                ],
            ))
            .child(group(
                "Kotlin",
                vec![
                    row("Kotlin LSP executable", &self.kotlin_cmd, self.kotlin_status.clone(), "choose-kotlin"),
                    row("JAVA_HOME (optional)", &self.kotlin_home, (String::new(), true), "choose-kotlin-home"),
                ],
            ))
            .child(group(
                "TypeScript",
                vec![row("TypeScript 7 executable", &self.typescript_cmd, self.typescript_status.clone(), "choose-typescript")],
            ))
            .child(group(
                "Rust",
                vec![row("rust-analyzer executable", &self.rust_cmd, self.rust_status.clone(), "choose-rust-analyzer")],
            ))
            .child(
                Label::new("Servers restart after saving. Their state lives in RAD's cache, not in your projects.")
                    .text_xs()
                    .text_color(muted),
            )
            .when_some(self.error.clone(), |d, e| d.child(Label::new(e).text_sm().text_color(danger)))
    }
}

/// One agent in Agent Settings.
struct AgentRow {
    agent: Agent,
    enabled: bool,
    command: Entity<InputState>,
    hooks: bool,
}

/// Agent Settings: for Claude, Codex and OpenCode, whether the Terminal view shows the agent and
/// the command that starts it; for Claude and Codex also the hook setting.
pub struct AgentSettingsView {
    config_dir: PathBuf,
    rows: Vec<AgentRow>,
    error: Option<String>,
}

impl AgentSettingsView {
    pub fn new(config_dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let agents = crate::config::agents(cx);
        let rows = Agent::ALL
            .into_iter()
            .map(|agent| {
                let settings = agents.get(agent);
                AgentRow {
                    agent,
                    enabled: settings.enabled,
                    command: input(window, cx, &settings.command, agent.program()),
                    hooks: settings.hooks == Some(true),
                }
            })
            .collect();
        Self {
            config_dir,
            rows,
            error: None,
        }
    }

    /// Saves the settings in `config.json` and gives them to every window. False, with the
    /// reason shown, when the file cannot be written.
    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let mut agents = Agents::default();
        for row in &self.rows {
            let command = row.command.read(cx).value();
            *agents.get_mut(row.agent) =
                AgentSettings::new(row.agent, row.enabled, &command, row.hooks);
        }
        match crate::config::update_agents(&self.config_dir, &agents) {
            Ok(()) => {
                cx.set_global(agents);
                true
            }
            Err(e) => {
                self.error = Some(format!("Could not save config.json: {e}"));
                cx.notify();
                false
            }
        }
    }
}

impl Render for AgentSettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let danger = cx.theme().danger;
        let blocks: Vec<Div> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let hooks = row.agent.has_hooks().then(|| {
                    Checkbox::new(("agent-hooks", i))
                        .label("Pass hook information")
                        .checked(row.hooks)
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            this.rows[i].hooks = *on;
                            cx.notify();
                        }))
                });
                v_flex()
                    .gap_2()
                    .child(
                        Checkbox::new(("agent-enabled", i))
                            .label(row.agent.name())
                            .checked(row.enabled)
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                this.rows[i].enabled = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        v_flex()
                            .pl_6()
                            .gap_2()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(div().w(px(80.)).child(Label::new("Command").text_sm()))
                                    .child(div().flex_1().child(Input::new(&row.command).small())),
                            )
                            .children(hooks),
                    )
            })
            .collect();
        v_flex()
            .gap_4()
            .w(px(420.))
            .children(blocks)
            .when_some(self.error.clone(), |d, e| {
                d.child(Label::new(e).text_sm().text_color(danger))
            })
    }
}

//! Language Settings and Launch Settings dialogs (recovery: choose an executable or runtime).

use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::language::LanguageManager;
use crate::language::launch::{JDT_MIN_JAVA, java_major};
use crate::language::settings::{LanguageSettings, ServerCommand, resolve};
use crate::platform;
use crate::terminal::launch::{join_args, split_args};
use crate::workspace::model::{LaunchConfig, LaunchConfigId, ProjectId};
use crate::workspace::session::WorkspaceSession;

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
    session: Entity<WorkspaceSession>,
    java_cmd: Entity<InputState>,
    java_home: Entity<InputState>,
    kotlin_cmd: Entity<InputState>,
    kotlin_home: Entity<InputState>,
    error: Option<String>,
    /// Newest Java 25+ found in the background (`None` while looking).
    auto_java: Option<Option<PathBuf>>,
    java_status: (String, bool),
    java_runtime: (String, bool),
    kotlin_status: (String, bool),
    _probe: Task<()>,
    _subs: Vec<Subscription>,
}

impl LanguageSettingsView {
    pub fn new(
        language: Entity<LanguageManager>,
        session: Entity<WorkspaceSession>,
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
        // Status is recomputed on edits only; never by running processes during render.
        let subs = [&java_cmd, &java_home, &kotlin_cmd, &kotlin_home]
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
            error: None,
            auto_java: None,
            java_status: (String::new(), true),
            java_runtime: (String::new(), true),
            kotlin_status: (String::new(), true),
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
            .login_env
            .as_deref()
            .map(|e| e.path_dirs())
            .unwrap_or_else(|| platform::LoginEnvironment::default().path_dirs());
        let status = |cmd: &ServerCommand| match resolve(cmd, &dirs) {
            Ok(p) => (format!("Found: {}", platform::tilde(&p)), true),
            Err(e) => (e, false),
        };
        self.java_status = status(&s.java);
        self.kotlin_status = status(&s.kotlin);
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
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let fields = self.read(cx);
        let change = move |s: &mut LanguageSettings| {
            s.java.command = fields.java.command;
            s.java.java_home = fields.java.java_home;
            s.kotlin.command = fields.kotlin.command;
            s.kotlin.java_home = fields.kotlin.java_home;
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
        let (java_status, java_ok) = self.java_status.clone();
        let (kotlin_status, kotlin_ok) = self.kotlin_status.clone();
        let java_runtime = self.java_runtime.clone();
        let row = |label: &'static str,
                   field: &Entity<InputState>,
                   note: (String, bool),
                   chooser: bool,
                   id: &'static str,
                   cx: &mut Context<Self>| {
            let target = field.clone();
            v_flex()
                .gap_1()
                .child(Label::new(label).text_sm().font_semibold())
                .child(
                    h_flex()
                        .gap_1()
                        .child(div().flex_1().child(Input::new(field).small()))
                        .when(chooser, |h| {
                            h.child(Button::new(id).small().label("Choose…").on_click(
                                move |_, window, cx| choose_file(target.clone(), window, cx),
                            ))
                        }),
                )
                .child(Label::new(note.0).text_xs().text_color(if note.1 {
                    cx.theme().muted_foreground
                } else {
                    cx.theme().danger
                }))
        };
        v_flex()
            .gap_3()
            .w(px(560.))
            .child(row("JDT LS executable (Java)", &self.java_cmd, (java_status, java_ok), true, "choose-jdtls", cx))
            .child(row("Java runtime for JDT LS", &self.java_home, java_runtime, true, "choose-java-home", cx))
            .child(row("Kotlin LSP executable", &self.kotlin_cmd, (kotlin_status, kotlin_ok), true, "choose-kotlin", cx))
            .child(row("JAVA_HOME for the Kotlin LSP (optional)", &self.kotlin_home, (String::new(), true), true, "choose-kotlin-home", cx))
            .child(
                Label::new("Servers restart after saving. Their state lives in RAD's cache, not in your projects.")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .when_some(self.error.clone(), |d, e| d.child(Label::new(e).text_sm().text_color(cx.theme().danger)))
    }
}

struct ConfigRow {
    id: LaunchConfigId,
    name: Entity<InputState>,
    executable: Entity<InputState>,
    args: Entity<InputState>,
    cwd: Entity<InputState>,
    env: Entity<InputState>,
}

pub struct LaunchSettingsView {
    session: Entity<WorkspaceSession>,
    project: ProjectId,
    rows: Vec<ConfigRow>,
    error: Option<String>,
}

impl LaunchSettingsView {
    pub fn new(
        session: Entity<WorkspaceSession>,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let configs = session
            .read(cx)
            .workspace
            .project(project)
            .map(|p| p.launch_configs.clone())
            .unwrap_or_default();
        let mut this = Self {
            session,
            project,
            rows: Vec::new(),
            error: None,
        };
        for c in configs {
            this.push_row(&c, window, cx);
        }
        this
    }

    fn push_row(&mut self, c: &LaunchConfig, window: &mut Window, cx: &mut Context<Self>) {
        let env = c
            .env
            .iter()
            .map(|(k, v)| join_args(&[format!("{k}={v}")]))
            .collect::<Vec<_>>()
            .join(" ");
        self.rows.push(ConfigRow {
            id: c.id,
            name: input(window, cx, &c.name, "Name"),
            executable: input(
                window,
                cx,
                &c.executable,
                "Executable (name or absolute path)",
            ),
            args: input(window, cx, &join_args(&c.args), "Arguments"),
            cwd: input(
                window,
                cx,
                &c.cwd
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                "Start in (default: project root)",
            ),
            env: input(window, cx, &env, "Environment overrides: KEY=value …"),
        });
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = LaunchConfig::new("Claude", "claude", Vec::new());
        self.push_row(&c, window, cx);
        cx.notify();
    }

    /// Validates and stores the configurations. Returns false and shows the problem otherwise.
    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let mut out = Vec::new();
        for (ix, r) in self.rows.iter().enumerate() {
            let v = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
            let name = v(&r.name);
            let executable = v(&r.executable);
            if name.is_empty() || executable.is_empty() {
                self.error = Some(format!(
                    "Configuration {} needs a name and an executable.",
                    ix + 1
                ));
                cx.notify();
                return false;
            }
            let args = match split_args(&v(&r.args)) {
                Ok(a) => a,
                Err(e) => {
                    self.error = Some(format!("{name}: arguments: {e}"));
                    cx.notify();
                    return false;
                }
            };
            let mut env = BTreeMap::new();
            match split_args(&v(&r.env)) {
                Ok(pairs) => {
                    for p in pairs {
                        match p.split_once('=') {
                            Some((k, val))
                                if !k.is_empty()
                                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                            {
                                env.insert(k.to_string(), val.to_string());
                            }
                            _ => {
                                self.error = Some(format!(
                                    "{name}: environment entry “{p}” must look like KEY=value."
                                ));
                                cx.notify();
                                return false;
                            }
                        }
                    }
                }
                Err(e) => {
                    self.error = Some(format!("{name}: environment: {e}"));
                    cx.notify();
                    return false;
                }
            }
            let cwd = Some(v(&r.cwd)).filter(|s| !s.is_empty()).map(PathBuf::from);
            out.push(LaunchConfig {
                id: r.id,
                name,
                executable,
                args,
                cwd,
                env,
            });
        }
        let project = self.project;
        self.session.update(cx, |s, cx| {
            if let Some(p) = s.workspace.projects.iter_mut().find(|p| p.id == project) {
                p.launch_configs = out;
            }
            s.mark_dirty(cx);
            cx.notify();
        });
        true
    }
}

impl Render for LaunchSettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .session
            .read(cx)
            .workspace
            .project(self.project)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let mut col = v_flex().gap_3().w(px(620.)).child(
            Label::new(format!(
                "Saved commands for “{name}”. They run in the project folder unless you set another. Secrets do not belong here."
            ))
            .text_sm()
            .text_color(cx.theme().muted_foreground),
        );
        for (ix, r) in self.rows.iter().enumerate() {
            let exe = r.executable.clone();
            col = col.child(
                v_flex()
                    .gap_1()
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius)
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().flex_1().child(Input::new(&r.name).small()))
                            .child(
                                Button::new(("remove-launch", ix))
                                    .small()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .tooltip("Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.rows.remove(ix);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().flex_1().child(Input::new(&r.executable).small()))
                            .child(
                                Button::new(("choose-exe", ix))
                                    .small()
                                    .label("Choose…")
                                    .on_click(move |_, window, cx| {
                                        choose_file(exe.clone(), window, cx)
                                    }),
                            ),
                    )
                    .child(Input::new(&r.args).small())
                    .child(Input::new(&r.cwd).small())
                    .child(Input::new(&r.env).small()),
            );
        }
        col.child(
            Button::new("add-launch")
                .small()
                .icon(IconName::Plus)
                .label("Add Command")
                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
        )
        .when_some(self.error.clone(), |d, e| {
            d.child(Label::new(e).text_sm().text_color(cx.theme().danger))
        })
    }
}

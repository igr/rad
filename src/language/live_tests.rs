//! Live checks against the real JDT LS and Kotlin LSP on `tests/fixtures`, and TypeScript 7 and
//! rust-analyzer on small projects they write. They start servers and take minutes, so they are
//! ignored by default: `cargo test --bin rad live_ -- --ignored --test-threads=1`.
//! `RAD_KOTLIN_LSP`, `RAD_TSC` and `RAD_RUST_ANALYZER` choose the servers' executables.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::build_root::{build_root_for, cargo_root, node_root};
use super::launch::{configuration_reply, initialize_params, jdt_settings, launch_plan};
use super::position::{LineIndex, PositionEncoding};
use super::process::{ServerProcess, StateLock};
use super::settings::LanguageSettings;
use super::transport::{Connection, Incoming};
use super::{Backend, NavTarget, ServerKey, parse_locations, spawn_process};
use crate::browse::document::{DocUri, file_uri};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn settings() -> LanguageSettings {
    let mut s = LanguageSettings::default();
    let kotlin = repo().join(".tools/kotlin-lsp/271.2085.0/bin/intellij-server");
    s.kotlin.command =
        std::env::var("RAD_KOTLIN_LSP").unwrap_or_else(|_| kotlin.display().to_string());
    if let Ok(tsc) = std::env::var("RAD_TSC") {
        s.typescript.command = tsc;
    }
    if let Ok(rust_analyzer) = std::env::var("RAD_RUST_ANALYZER") {
        s.rust.command = rust_analyzer;
    }
    s
}

struct LiveServer {
    conn: Arc<Connection>,
    _process: ServerProcess,
    ready: Arc<AtomicBool>,
    _state: tempfile::TempDir,
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        let (_, _r) = self.conn.request("shutdown", Value::Null);
        let _ = self.conn.notify("exit", Value::Null);
        // Then dropping `_process` kills what is left of the group.
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn wait<T>(rx: futures::channel::oneshot::Receiver<T>, secs: u64) -> Option<T> {
    smol::block_on(async {
        futures::select! {
            r = futures::FutureExt::fuse(rx) => r.ok(),
            _ = futures::FutureExt::fuse(smol::Timer::after(Duration::from_secs(secs))) => None,
        }
    })
}

impl LiveServer {
    fn start(backend: Backend, build: &Path) -> Self {
        let key = ServerKey {
            backend,
            build: match backend {
                Backend::TypeScript => node_root(build, build).unwrap(),
                Backend::Rust => cargo_root(build, build).expect("Cargo.toml"),
                _ => build_root_for(build, build, None).expect("build root"),
            },
        };
        let state = tempfile::tempdir().unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        let lock = StateLock::acquire(state.path(), Duration::ZERO).unwrap();
        let plan = launch_plan(&key, &settings(), &lock.dir, &dirs, None).expect("launch plan");
        let (process, conn, rx, init_options) =
            spawn_process(state.path(), &key, plan, lock).expect("spawn server");
        let ready = Arc::new(AtomicBool::new(false));
        let r = ready.clone();
        let c = conn.clone();
        let state_dir = state.path().to_path_buf();
        std::thread::spawn(move || {
            while let Ok(msg) = rx.recv_blocking() {
                match msg {
                    Incoming::Request { id, method, params } => {
                        let result = if method == "workspace/configuration" {
                            configuration_reply(backend, &state_dir, &params)
                        } else {
                            Value::Null
                        };
                        let _ = c.respond(id, Ok(result));
                    }
                    Incoming::Notification { method, params } => {
                        let ready_now = (method == "language/status"
                            && params["type"] == "ServiceReady")
                            || (method == "intellij/workspaceImportState"
                                && params["phase"] == "FINISHED");
                        if ready_now {
                            r.store(true, Ordering::SeqCst);
                        }
                    }
                    Incoming::Closed => break,
                }
            }
        });
        let (_, init) = conn.request("initialize", initialize_params(&key, &init_options));
        let result = wait(init, 120)
            .expect("initialize answered")
            .expect("initialize ok");
        assert!(result["capabilities"].is_object());
        conn.notify("initialized", json!({})).unwrap();
        if backend == Backend::Java {
            conn.notify(
                "workspace/didChangeConfiguration",
                json!({"settings": jdt_settings()}),
            )
            .unwrap();
        }
        LiveServer {
            conn,
            _process: process,
            ready,
            _state: state,
        }
    }

    fn open(&self, path: &Path, language: &str) -> String {
        let text = std::fs::read_to_string(path).unwrap();
        self.conn
            .notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": file_uri(path).unwrap().as_str(), "languageId": language, "version": 1, "text": text}}),
            )
            .unwrap();
        text
    }

    fn request(&self, method: &str, params: Value) -> Value {
        let (_, rx) = self.conn.request(method, params);
        wait(rx, 120).expect("answer").unwrap_or(Value::Null)
    }

    /// Asks at the `nth` occurrence of `needle` in `path`, retrying while the server imports.
    fn locations(
        &self,
        method: &str,
        path: &Path,
        text: &str,
        needle: &str,
        nth: usize,
    ) -> Vec<NavTarget> {
        let offset = text.match_indices(needle).nth(nth).expect("needle").0;
        let pos = LineIndex::new(text).lsp_position(text, offset, PositionEncoding::Utf16);
        let mut params =
            json!({"textDocument": {"uri": file_uri(path).unwrap().as_str()}, "position": pos});
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration": true});
        }
        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            let targets = parse_locations(
                &self.request(method, params.clone()),
                PositionEncoding::Utf16,
                "test",
            );
            if !targets.is_empty() || Instant::now() > deadline {
                return targets;
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    }

    fn wait_ready(&self, secs: u64) {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while !self.ready.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Text covered by a target range, converted with RAD's UTF-16 code.
fn covered(t: &NavTarget) -> String {
    let path = t.uri.path().expect("file target");
    let text = std::fs::read_to_string(path).unwrap();
    let idx = LineIndex::new(&text);
    let start = idx.lsp_offset(&text, t.range.start, t.encoding);
    let end = idx.lsp_offset(&text, t.range.end, t.encoding);
    text[start..end].to_string()
}

fn file_name(t: &NavTarget) -> String {
    t.uri
        .path()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[test]
#[ignore = "starts JDT LS; run with --ignored"]
fn live_jdt_java_maven() {
    let root = repo().join("tests/fixtures/java-maven");
    let server = LiveServer::start(Backend::Java, &root);
    server.wait_ready(180);
    let app = root.join("app/src/main/java/com/example/app/App.java");
    let text = server.open(&app, "java");

    // Cross-module call after non-ASCII text on the same line.
    let greet = server.locations("textDocument/definition", &app, &text, "greet(greeting)", 0);
    assert_eq!(greet.len(), 1, "{greet:?}");
    assert_eq!(file_name(&greet[0]), "Greeter.java");
    assert_eq!(covered(&greet[0]), "greet");

    // Emoji before the symbol (UTF-16 surrogate pairs), one and eight rockets.
    for nth in [0, 1] {
        let compute = server.locations("textDocument/definition", &app, &text, "compute()", nth);
        assert_eq!(compute.len(), 1);
        assert_eq!(covered(&compute[0]), "compute");
        assert_eq!(compute[0].range.start.line, 19);
    }

    // References from the declaration (also after an emoji).
    let refs = server.locations("textDocument/references", &app, &text, "compute()", 2);
    let call_lines: Vec<u32> = refs.iter().map(|r| r.range.start.line).collect();
    assert!(
        call_lines.contains(&11) && call_lines.contains(&12),
        "{call_lines:?}"
    );
    assert!(refs.iter().all(|r| covered(r).starts_with("compute")));

    // Into a CRLF file and into a module directory whose name has a space.
    let triple = server.locations("textDocument/definition", &app, &text, "triple(", 0);
    assert_eq!(file_name(&triple[0]), "CrlfMath.java");
    assert_eq!(covered(&triple[0]), "triple");
    let join = server.locations("textDocument/definition", &app, &text, "joinWords(", 0);
    assert!(
        join[0]
            .uri
            .path()
            .unwrap()
            .to_string_lossy()
            .contains("/util lib/")
    );
    assert_eq!(covered(&join[0]), "joinWords");

    // Dependency source: a jdt:// virtual document with real source text.
    let pad = server.locations("textDocument/definition", &app, &text, "leftPad(", 0);
    let DocUri::Virtual(uri) = &pad[0].uri else {
        panic!("expected a virtual document, got {:?}", pad[0].uri)
    };
    assert!(uri.starts_with("jdt://"));
    let content = server.request("java/classFileContents", json!({"uri": uri}));
    let source = content.as_str().unwrap_or_default();
    assert!(
        source.contains("public static String leftPad"),
        "dependency source missing"
    );
    let lines: Vec<&str> = source.lines().collect();
    let decl = lines[pad[0].range.start.line as usize];
    assert!(decl.contains("leftPad"), "{decl}");

    // RAD kept JDT metadata out of the project.
    assert!(!root.join(".project").exists() && !root.join("app/.classpath").exists());
}

#[test]
#[ignore = "starts the Kotlin LSP; run with --ignored"]
fn live_kotlin_gradle() {
    let root = repo().join("tests/fixtures/kotlin-gradle");
    let server = LiveServer::start(Backend::Kotlin, &root);
    server.wait_ready(240);
    let main = root.join("app/src/main/kotlin/com/example/app/Main.kt");
    let text = server.open(&main, "kotlin");

    let shout = server.locations("textDocument/definition", &main, &text, "shout()", 1);
    assert_eq!(file_name(&shout[0]), "StringExt.kt");
    assert_eq!(covered(&shout[0]), "shout");

    for (needle, line) in [
        ("area(2.0)", 4u32),
        ("area(3, 4)", 6),
        ("area(Square(5))", 8),
    ] {
        let t = server.locations("textDocument/definition", &main, &text, needle, 0);
        assert_eq!(t.len(), 1, "{needle}: {t:?}");
        assert_eq!(file_name(&t[0]), "Geometry.kt");
        assert_eq!(
            t[0].range.start.line, line,
            "{needle} picked the wrong overload"
        );
        assert_eq!(covered(&t[0]), "area");
    }

    let ext = root.join("core/src/main/kotlin/com/example/core/StringExt.kt");
    let ext_text = server.open(&ext, "kotlin");
    let refs = server.locations("textDocument/references", &ext, &ext_text, "shout()", 0);
    assert!(
        refs.iter().filter(|r| file_name(r) == "Main.kt").count() >= 2,
        "{refs:?}"
    );
}

#[test]
#[ignore = "starts both servers; run with --ignored"]
fn live_mixed_directions() {
    let root = repo().join("tests/fixtures/mixed-java-kotlin");
    let java_main = root.join("src/main/java/com/example/mixed/JavaMain.java");
    let kotlin_service = root.join("src/main/kotlin/com/example/mixed/KotlinService.kt");

    // Kotlin -> Java with the Kotlin LSP: supported.
    let kotlin = LiveServer::start(Backend::Kotlin, &root);
    kotlin.wait_ready(240);
    let kt = kotlin.open(&kotlin_service, "kotlin");
    let greet = kotlin.locations(
        "textDocument/definition",
        &kotlin_service,
        &kt,
        "greetFromJava",
        0,
    );
    assert_eq!(file_name(&greet[0]), "JavaGreeter.java");
    assert_eq!(covered(&greet[0]), "greetFromJava");
    drop(kotlin);

    // Java -> Kotlin with JDT LS: not supported by the server (recorded, not hidden).
    let jdt = LiveServer::start(Backend::Java, &root);
    jdt.wait_ready(240);
    let java = jdt.open(&java_main, "java");
    let to_java = jdt.locations(
        "textDocument/definition",
        &java_main,
        &java,
        "greetFromJava",
        0,
    );
    assert_eq!(
        covered(&to_java[0]),
        "greetFromJava",
        "Java -> Java must still work"
    );
    let offset = java.find("describe()").unwrap();
    let pos = LineIndex::new(&java).lsp_position(&java, offset, PositionEncoding::Utf16);
    let v = jdt.request(
        "textDocument/definition",
        json!({"textDocument": {"uri": file_uri(&java_main).unwrap().as_str()}, "position": pos}),
    );
    assert!(
        parse_locations(&v, PositionEncoding::Utf16, "").is_empty(),
        "JDT now resolves Kotlin declarations: update docs/compatibility.md"
    );
    assert!(super::contains_kotlin_sources(&root));
}

#[test]
#[ignore = "starts rust-analyzer; run with --ignored"]
fn live_rust_analyzer_definition() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    let lib = root.join("src/lib.rs");
    std::fs::write(
        &lib,
        "pub fn greet() -> u32 {\n    1\n}\n\npub fn call() -> u32 {\n    greet()\n}\n",
    )
    .unwrap();
    let server = LiveServer::start(Backend::Rust, root);
    let text = server.open(&lib, "rust");
    let greet = server.locations("textDocument/definition", &lib, &text, "greet", 1);
    assert_eq!(greet.len(), 1, "{greet:?}");
    assert_eq!(covered(&greet[0]), "greet");
    assert_eq!(greet[0].range.start.line, 0);
}

#[test]
#[ignore = "starts TypeScript 7; run with --ignored"]
fn live_typescript_definition() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("package.json"), "{}").unwrap();
    std::fs::write(
        root.join("a.ts"),
        "export function greet() {\n  return 1;\n}\n",
    )
    .unwrap();
    let b = root.join("b.ts");
    std::fs::write(&b, "import { greet } from \"./a\";\ngreet();\n").unwrap();
    let server = LiveServer::start(Backend::TypeScript, root);
    let text = server.open(&b, "typescript");
    let greet = server.locations("textDocument/definition", &b, &text, "greet", 1);
    assert_eq!(greet.len(), 1, "{greet:?}");
    assert_eq!(file_name(&greet[0]), "a.ts");
    assert_eq!(covered(&greet[0]), "greet");
}

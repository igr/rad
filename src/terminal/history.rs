//! Past Claude and Codex sessions of a project folder, for the Terminal view's folders.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::launch::{folder_environment_command, shell_quote};
use crate::config::ShellCommand;
use crate::platform;

/// How many sessions an open folder lists at first, and how many more each "…more" adds.
pub const LISTED: usize = 7;
/// Claude appends its title lines again and again; the file's end has the latest.
const CLAUDE_TAIL: u64 = 256 * 1024;
/// Codex rollouts read for each session asked for, newest first: most can be of other folders
/// or `codex exec` runs.
const CODEX_ROLLOUTS_PER_SESSION: usize = 40;
/// Claude session files read for each session asked for, newest first, to find the sessions its
/// own list shows.
const CLAUDE_FILES_PER_SESSION: usize = 10;
/// The start of a Codex rollout searched for the first typed message.
const CODEX_HEAD: u64 = 64 * 1024;

/// The built-in programs of the Terminal view. It lists the sessions of Claude and Codex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agent {
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}

/// A session of an agent that can be resumed.
#[derive(Clone, Debug, PartialEq)]
pub struct PastSession {
    pub id: String,
    pub title: String,
    pub modified: SystemTime,
}

impl Agent {
    pub const ALL: [Agent; 4] = [
        Agent::Claude,
        Agent::Codex,
        Agent::OpenCode,
        Agent::Antigravity,
    ];

    /// The program that starts the agent when its settings name no other command.
    pub fn program(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::OpenCode => "opencode",
            Agent::Antigravity => "agy",
        }
    }

    /// The name of the agent's button and menu item.
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "Codex",
            Agent::OpenCode => "OpenCode",
            Agent::Antigravity => "Antigravity",
        }
    }

    /// Whether RAD lists the agent's past sessions. OpenCode and Antigravity keep them in their
    /// own databases.
    pub fn lists_sessions(self) -> bool {
        !matches!(self, Agent::OpenCode | Agent::Antigravity)
    }

    /// The command that starts a new session with `program`, the agent's command from its
    /// settings; the icon is the agent's own.
    pub fn command(self, program: &str) -> ShellCommand {
        ShellCommand {
            name: self.name().into(),
            command: program.into(),
            icon: Some(self.program().into()),
        }
    }

    /// The command that resumes `past` with `program`, named after it.
    pub fn resume(self, program: &str, past: &PastSession) -> ShellCommand {
        let id = shell_quote(&past.id);
        let command = match self {
            Agent::Claude => format!("{program} --resume {id}"),
            Agent::Codex => format!("{program} resume {id}"),
            Agent::OpenCode => format!("{program} --session {id}"),
            Agent::Antigravity => format!("{program} --conversation {id}"),
        };
        ShellCommand {
            name: past.title.clone(),
            command,
            icon: Some(self.program().into()),
        }
    }

    /// The `limit` newest sessions started in `folder`, read from `homes`.
    pub fn sessions(self, homes: &AgentHomes, folder: &Path, limit: usize) -> Vec<PastSession> {
        match self {
            Agent::Claude => claude_sessions(&homes.claude, folder, limit),
            Agent::Codex => codex_sessions(&homes.codex, folder, limit),
            Agent::OpenCode | Agent::Antigravity => Vec::new(),
        }
    }
}

/// The folders where Claude and Codex keep their sessions: `CLAUDE_CONFIG_DIR` and `CODEX_HOME`
/// of `env`, else `~/.claude` and `~/.codex`.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentHomes {
    pub claude: PathBuf,
    pub codex: PathBuf,
}

impl AgentHomes {
    pub fn new(home: &Path, env: &BTreeMap<String, String>) -> AgentHomes {
        let dir = |var: &str, default: &str| match env.get(var) {
            Some(value) if !value.is_empty() => PathBuf::from(value),
            _ => home.join(default),
        };
        AgentHomes {
            claude: dir("CLAUDE_CONFIG_DIR", ".claude"),
            codex: dir("CODEX_HOME", ".codex"),
        }
    }

    /// The folders of a terminal in `folder`, as the login `shell` gives them there. A shell that
    /// does not answer in time gives the default folders.
    pub fn of_folder(shell: &Path, home: &Path, folder: &Path) -> AgentHomes {
        let command = folder_environment_command(shell, folder);
        let env = platform::environment_of(command, Duration::from_secs(15)).unwrap_or_default();
        AgentHomes::new(home, &env)
    }
}

/// The commands of `config.json` without the ones that only run an agent's command, `built_in`:
/// those are built in.
pub fn extra_commands(commands: &[ShellCommand], built_in: &[&str]) -> Vec<ShellCommand> {
    commands
        .iter()
        .filter(|c| !built_in.contains(&c.command.trim()))
        .cloned()
        .collect()
}

/// How long ago `then` was: "now", "5 min", "3 h", "2 d".
pub fn age(now: SystemTime, then: SystemTime) -> String {
    let secs = now.duration_since(then).map_or(0, |d| d.as_secs());
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{} min", secs / 60),
        3600..86400 => format!("{} h", secs / 3600),
        _ => format!("{} d", secs / 86400),
    }
}

/// Claude's folder for the sessions started in `folder`: every character other than an ASCII
/// letter or digit becomes `-` (one per UTF-16 unit, as Claude counts them).
pub fn claude_folder_name(folder: &Path) -> String {
    folder
        .to_string_lossy()
        .encode_utf16()
        .map(|u| match u8::try_from(u) {
            Ok(b) if b.is_ascii_alphanumeric() => b as char,
            _ => '-',
        })
        .collect()
}

/// The `limit` newest sessions of `folder` in `claude` (`~/.claude`), newest first: the ones
/// Claude's own list shows.
pub fn claude_sessions(claude: &Path, folder: &Path, limit: usize) -> Vec<PastSession> {
    let dir = claude.join("projects").join(claude_folder_name(folder));
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(PathBuf, SystemTime)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl") && p.is_file())
        .map(|p| {
            let at = modified(&p);
            (p, at)
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files
        .into_iter()
        .take(CLAUDE_FILES_PER_SESSION * limit)
        .filter_map(|(path, modified)| {
            let id = path.file_stem()?.to_string_lossy().into_owned();
            let title = claude_title(&path).filter(|_| session_id(&id))?;
            Some(PastSession {
                id,
                title,
                modified,
            })
        })
        .take(limit)
        .collect()
}

/// The last name given to the session, else Claude's last title, else the last prompt. `None`
/// for a session Claude's own list leaves out: nothing was said, a side chain, or a run of the
/// SDK (`claude -p`).
fn claude_title(path: &Path) -> Option<String> {
    let tail = read_tail(path, CLAUDE_TAIL)?;
    let (mut custom, mut ai, mut prompt) = (None, None, None);
    for line in tail.lines() {
        if line.contains("\"entrypoint\":\"sdk-") || line.contains("\"isSidechain\":true") {
            return None;
        }
        let kinds = ["\"custom-title\"", "\"ai-title\"", "\"last-prompt\""];
        if !kinds.iter().any(|k| line.contains(k)) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let text = |key: &str| v.get(key).and_then(Value::as_str).and_then(one_line);
        match v.get("type").and_then(Value::as_str) {
            Some("custom-title") => custom = text("customTitle").or(custom),
            Some("ai-title") => ai = text("aiTitle").or(ai),
            Some("last-prompt") => prompt = text("lastPrompt").or(prompt),
            _ => {}
        }
    }
    custom.or(ai).or(prompt)
}

/// A session id as Claude and Codex write it (a UUID): only hex digits and `-`, so it is safe in
/// a shell command under any shell.
fn session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The `limit` newest sessions whose folder is `folder` in `codex` (`~/.codex`), newest first.
pub fn codex_sessions(codex: &Path, folder: &Path, limit: usize) -> Vec<PastSession> {
    let mut rollouts: Vec<(PathBuf, SystemTime)> = Vec::new();
    collect_rollouts(&codex.join("sessions"), 3, &mut rollouts);
    rollouts.sort_by_key(|f| std::cmp::Reverse(f.1));
    let mut names: Option<HashMap<String, String>> = None;
    let mut found = Vec::new();
    for (path, modified) in rollouts
        .into_iter()
        .take(CODEX_ROLLOUTS_PER_SESSION * limit)
    {
        let Some((id, cwd)) = codex_meta(&path) else {
            continue;
        };
        if Path::new(&cwd) != folder || !session_id(&id) {
            continue;
        }
        let names = names.get_or_insert_with(|| codex_names(&codex.join("session_index.jsonl")));
        let title = names
            .get(&id)
            .cloned()
            .or_else(|| codex_first_message(&path))
            .unwrap_or_else(|| "Untitled".into());
        found.push(PastSession {
            id,
            title,
            modified,
        });
        if found.len() == limit {
            break;
        }
    }
    found
}

/// The rollout files under `dir` (`sessions/<year>/<month>/<day>`).
fn collect_rollouts(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if depth > 0 && path.is_dir() {
            collect_rollouts(&path, depth - 1, out);
        } else if depth == 0
            && path.extension().is_some_and(|e| e == "jsonl")
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("rollout-"))
        {
            out.push((path.clone(), modified(&path)));
        }
    }
}

/// The id and the folder from a rollout's first line (`session_meta`), for a session that
/// `codex resume` lists: one started in the terminal or the editor (`cli`, `vscode`, or no
/// source), not `exec`, MCP or a subagent.
fn codex_meta(path: &Path) -> Option<(String, String)> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?.take(1024 * 1024))
        .read_line(&mut line)
        .ok()?;
    let v: Value = serde_json::from_str(&line).ok()?;
    if v.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    let payload = v.get("payload")?;
    let interactive = match payload.get("source") {
        None | Some(Value::Null) => true,
        Some(source) => matches!(source.as_str(), Some("cli" | "vscode")),
    };
    let text = |key: &str| payload.get(key)?.as_str().map(str::to_string);
    interactive.then_some(())?;
    Some((text("id")?, text("cwd")?))
}

/// The names in Codex's session index; a later line for an id wins.
fn codex_names(path: &Path) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return names;
    };
    for v in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let id = v.get("id").and_then(Value::as_str);
        let name = v
            .get("thread_name")
            .and_then(Value::as_str)
            .and_then(one_line);
        if let (Some(id), Some(name)) = (id, name) {
            names.insert(id.to_string(), name);
        }
    }
    names
}

/// The first message typed in a rollout, without the setup text Codex sends first.
fn codex_first_message(path: &Path) -> Option<String> {
    let mut head = String::new();
    File::open(path)
        .ok()?
        .take(CODEX_HEAD)
        .read_to_string(&mut head)
        .ok()?;
    head.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            let payload = v.get("payload")?;
            match (v.get("type")?.as_str()?, payload.get("type")?.as_str()?) {
                ("event_msg", "user_message") => {
                    payload.get("message")?.as_str().map(str::to_string)
                }
                ("response_item", "message") if payload.get("role")?.as_str()? == "user" => {
                    let parts = payload.get("content")?.as_array()?;
                    let texts = parts.iter().filter_map(|p| p.get("text")?.as_str());
                    Some(texts.collect::<Vec<_>>().join(" "))
                }
                _ => None,
            }
        })
        .map(|text| text.trim().to_string())
        .filter(|text| !text.starts_with('<') && !text.starts_with("# AGENTS.md"))
        .find_map(|text| one_line(&text))
}

/// The last `bytes` of a file as text; a line cut at the start is left out.
fn read_tail(path: &Path, bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Some(match (start > 0, text.find('\n')) {
        (true, Some(cut)) => text[cut + 1..].to_string(),
        (true, None) => String::new(),
        (false, _) => text,
    })
}

/// `text` on one line with single spaces, at most 120 characters; `None` when blank.
fn one_line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then(|| line.chars().take(120).collect())
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use serde_json::json;

    use super::*;
    use crate::config::ShellCommand;

    /// Writes `lines` as a JSON Lines file changed at second `at`.
    fn write(path: &Path, lines: &[serde_json::Value], at: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(path, text).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(at))
            .unwrap();
    }

    fn claude_file(home: &Path, folder: &str, id: &str) -> PathBuf {
        home.join(".claude/projects")
            .join(claude_folder_name(Path::new(folder)))
            .join(format!("{id}.jsonl"))
    }

    fn homes(home: &Path) -> AgentHomes {
        AgentHomes::new(home, &BTreeMap::new())
    }

    fn codex_file(home: &Path, id: &str) -> PathBuf {
        home.join(format!(
            ".codex/sessions/2026/12/01/rollout-2026-12-01T10-00-00-{id}.jsonl"
        ))
    }

    fn meta(id: &str, cwd: &str) -> serde_json::Value {
        json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd, "base_instructions": "x"}})
    }

    fn user_text(text: &str) -> serde_json::Value {
        json!({"type": "response_item", "payload": {"type": "message", "role": "user",
            "content": [{"type": "input_text", "text": text}]}})
    }

    fn by_id(list: &[PastSession]) -> Vec<(&str, &str)> {
        list.iter()
            .map(|s| (s.id.as_str(), s.title.as_str()))
            .collect()
    }

    #[test]
    fn claude_folder_names_replace_every_other_character() {
        assert_eq!(
            claude_folder_name(Path::new("/Users/me/prj/igr/rad")),
            "-Users-me-prj-igr-rad"
        );
        assert_eq!(
            claude_folder_name(Path::new("/a/my.app_x/č")),
            "-a-my-app-x--"
        );
        assert_eq!(claude_folder_name(Path::new("/a/😀")), "-a---");
    }

    #[test]
    fn claude_titles_prefer_the_custom_name_then_the_ai_title_then_the_last_prompt() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        let user = json!({"type": "user", "message": {"content": "custom-title in a prompt"}});
        write(
            &claude_file(home.path(), folder, "a1"),
            &[
                user.clone(),
                json!({"type": "last-prompt", "lastPrompt": "first prompt"}),
                json!({"type": "ai-title", "aiTitle": "AI one"}),
                json!({"type": "last-prompt", "lastPrompt": "second prompt"}),
                json!({"type": "ai-title", "aiTitle": "AI two"}),
            ],
            4,
        );
        write(
            &claude_file(home.path(), folder, "c2"),
            &[
                json!({"type": "custom-title", "customTitle": "Mine"}),
                json!({"type": "ai-title", "aiTitle": "AI later"}),
            ],
            3,
        );
        write(
            &claude_file(home.path(), folder, "b3"),
            &[json!({"type": "last-prompt", "lastPrompt": "Fix   the\n bug"})],
            2,
        );
        // Nothing was said: Claude does not list it either.
        write(&claude_file(home.path(), folder, "d4"), &[user], 1);
        let list = claude_sessions(&home.path().join(".claude"), Path::new(folder), 5);
        assert_eq!(
            by_id(&list),
            [("a1", "AI two"), ("c2", "Mine"), ("b3", "Fix the bug")]
        );
        assert_eq!(list[0].modified, UNIX_EPOCH + Duration::from_secs(4));
    }

    #[test]
    fn claude_lists_the_five_newest_sessions_of_the_folder() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        for n in 1..=7 {
            let title = json!({"type": "ai-title", "aiTitle": format!("T{n}")});
            write(
                &claude_file(home.path(), folder, &format!("{n}")),
                &[title],
                n,
            );
        }
        let other = json!({"type": "ai-title", "aiTitle": "Other"});
        write(&claude_file(home.path(), "/work/other", "o"), &[other], 99);
        let dir = claude_file(home.path(), folder, "x").with_file_name("");
        fs::create_dir_all(dir.join("7")).unwrap();
        fs::write(dir.join("notes.txt"), "not a session").unwrap();
        let list = claude_sessions(&home.path().join(".claude"), Path::new(folder), 5);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["7", "6", "5", "4", "3"]);
    }

    #[test]
    fn claude_reads_the_title_from_the_end_of_a_long_file() {
        let home = tempfile::tempdir().unwrap();
        let path = claude_file(home.path(), "/work/rad", "f0");
        let mut lines = vec![json!({"type": "ai-title", "aiTitle": "Old"})];
        let filler = "x".repeat(1000);
        lines.extend((0..400).map(|_| json!({"type": "user", "message": {"content": filler}})));
        lines.push(json!({"type": "ai-title", "aiTitle": "New"}));
        lines.push(json!({"type": "user", "message": {"content": filler}}));
        write(&path, &lines, 1);
        assert!(fs::metadata(&path).unwrap().len() > 300 * 1024);
        let list = claude_sessions(&home.path().join(".claude"), Path::new("/work/rad"), 5);
        assert_eq!(by_id(&list), [("f0", "New")]);
    }

    #[test]
    fn sessions_with_other_ids_are_not_listed() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        let title = json!({"type": "ai-title", "aiTitle": "T"});
        // A name that, in a shell command, would end the quoting under fish.
        let hostile = "\\';touch PWNED;#";
        write(
            &claude_file(home.path(), folder, hostile),
            std::slice::from_ref(&title),
            2,
        );
        write(&claude_file(home.path(), folder, "0a1b-2c"), &[title], 1);
        let list = claude_sessions(&home.path().join(".claude"), Path::new(folder), 5);
        assert_eq!(by_id(&list), [("0a1b-2c", "T")]);
        write(&codex_file(home.path(), "x"), &[meta(hostile, folder)], 2);
        write(&codex_file(home.path(), "y"), &[meta("0a1b-2c", folder)], 1);
        let list = codex_sessions(&home.path().join(".codex"), Path::new(folder), 5);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["0a1b-2c"]);
    }

    #[test]
    fn claude_lists_only_sessions_that_its_own_list_shows() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        let said = |entrypoint: &str| {
            json!({"type": "user", "entrypoint": entrypoint, "isSidechain": false,
                "message": {"content": "hi"}})
        };
        let title = json!({"type": "ai-title", "aiTitle": "T"});
        let files = [
            ("a1", vec![said("cli"), title.clone()], 1),
            ("a2", vec![said("claude-desktop"), title.clone()], 2),
            ("a3", vec![said("sdk-cli"), title.clone()], 3),
            ("a4", vec![said("sdk-ts"), title.clone()], 4),
            (
                "a5",
                vec![json!({"type": "user", "isSidechain": true}), title],
                5,
            ),
            ("a6", vec![said("cli")], 6),
        ];
        for (id, lines, at) in files {
            write(&claude_file(home.path(), folder, id), &lines, at);
        }
        let list = claude_sessions(&home.path().join(".claude"), Path::new(folder), 5);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a2", "a1"]);
    }

    #[test]
    fn codex_lists_only_interactive_sessions() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        let with_source = |id: &str, source: serde_json::Value| json!({"type": "session_meta", "payload": {"id": id, "cwd": folder, "source": source}});
        let files = [
            ("a", with_source("a", json!("cli")), 1),
            ("b", with_source("b", json!("vscode")), 2),
            ("c", meta("c", folder), 3),
            ("d", with_source("d", json!("exec")), 4),
            ("e", with_source("e", json!("mcp")), 5),
            (
                "f",
                with_source("f", json!({"subagent": {"thread_spawn": {}}})),
                6,
            ),
        ];
        for (id, line, at) in files {
            write(&codex_file(home.path(), id), &[line], at);
        }
        let list = codex_sessions(&home.path().join(".codex"), Path::new(folder), 5);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
    }

    #[test]
    fn codex_lists_the_newest_sessions_of_the_folder_only() {
        let home = tempfile::tempdir().unwrap();
        for (id, cwd, at) in [
            ("a", "/work/rad", 3),
            ("b", "/work/rad", 5),
            ("c", "/work/other", 9),
            ("d", "/work/rad/sub", 8),
            ("e", "/work/rad", 1),
        ] {
            write(&codex_file(home.path(), id), &[meta(id, cwd)], at);
        }
        let broken = codex_file(home.path(), "f");
        fs::write(&broken, "{ not json\n").unwrap();
        let list = codex_sessions(&home.path().join(".codex"), Path::new("/work/rad"), 2);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
    }

    #[test]
    fn claude_reads_further_back_for_a_longer_list() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        for n in 1..=3 {
            let title = json!({"type": "ai-title", "aiTitle": format!("T{n}")});
            write(
                &claude_file(home.path(), folder, &format!("{n}")),
                &[title],
                n,
            );
        }
        // Newer `claude -p` runs, which Claude's own list leaves out.
        let sdk = json!({"type": "user", "entrypoint": "sdk-cli", "message": {"content": "hi"}});
        for n in 0..60 {
            let path = claude_file(home.path(), folder, &format!("a{n}"));
            write(&path, std::slice::from_ref(&sdk), 100 + n);
        }
        let claude = home.path().join(".claude");
        assert!(claude_sessions(&claude, Path::new(folder), 1).is_empty());
        let list = claude_sessions(&claude, Path::new(folder), 8);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["3", "2", "1"]);
    }

    #[test]
    fn codex_reads_further_back_for_a_longer_list() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        for (id, at) in [("a", 1), ("b", 2), ("c", 3)] {
            write(&codex_file(home.path(), id), &[meta(id, folder)], at);
        }
        // Newer `codex exec` runs, such as the commit message script makes.
        for n in 0..250 {
            let id = format!("e{n}");
            let exec = json!({"type": "session_meta",
                "payload": {"id": id, "cwd": folder, "source": "exec"}});
            write(&codex_file(home.path(), &id), &[exec], 100 + n);
        }
        let codex = home.path().join(".codex");
        assert!(codex_sessions(&codex, Path::new(folder), 1).is_empty());
        let list = codex_sessions(&codex, Path::new(folder), 8);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
    }

    #[test]
    fn codex_titles_come_from_the_index_then_the_first_message() {
        let home = tempfile::tempdir().unwrap();
        let index = [
            json!({"id": "a", "thread_name": "Old name", "updated_at": "x"}),
            json!({"id": "a", "thread_name": "New name", "updated_at": "y"}),
            json!({"id": "c", "thread_name": "", "updated_at": "y"}),
        ];
        write(&home.path().join(".codex/session_index.jsonl"), &index, 1);
        write(&codex_file(home.path(), "a"), &[meta("a", "/work/rad")], 3);
        let setup = [
            meta("b", "/work/rad"),
            user_text("<environment_context>cwd</environment_context>"),
            user_text("# AGENTS.md instructions for /work/rad\nbe nice"),
            user_text("Add a pull\n  button"),
            user_text("Second message"),
        ];
        write(&codex_file(home.path(), "b"), &setup, 2);
        write(&codex_file(home.path(), "c"), &[meta("c", "/work/rad")], 1);
        let list = codex_sessions(&home.path().join(".codex"), Path::new("/work/rad"), 5);
        assert_eq!(
            by_id(&list),
            [
                ("a", "New name"),
                ("b", "Add a pull button"),
                ("c", "Untitled")
            ]
        );
    }

    #[test]
    fn the_shell_of_the_folder_can_move_where_claude_and_codex_keep_sessions() {
        let home = Path::new("/Users/me");
        let env = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let moved = AgentHomes::new(
            home,
            &env(&[
                ("CLAUDE_CONFIG_DIR", "/Users/me/.claude-work"),
                ("CODEX_HOME", "/Users/me/.codex-work"),
            ]),
        );
        assert_eq!(moved.claude, Path::new("/Users/me/.claude-work"));
        assert_eq!(moved.codex, Path::new("/Users/me/.codex-work"));
        // Not set, or set to nothing: the default folders.
        let plain = AgentHomes::new(home, &env(&[("CLAUDE_CONFIG_DIR", "")]));
        assert_eq!(plain.claude, Path::new("/Users/me/.claude"));
        assert_eq!(plain.codex, Path::new("/Users/me/.codex"));
    }

    #[test]
    fn claude_lists_the_sessions_of_the_config_folder_that_the_shell_gives() {
        let home = tempfile::tempdir().unwrap();
        let folder = "/work/rad";
        let default = claude_file(home.path(), folder, "1");
        let rest = default.strip_prefix(home.path().join(".claude")).unwrap();
        let work = home.path().join(".claude-work");
        let title = json!({"type": "ai-title", "aiTitle": "Work"});
        write(&work.join(rest), &[title], 1);
        let env = BTreeMap::from([("CLAUDE_CONFIG_DIR".to_string(), work.display().to_string())]);
        let titles = |homes: &AgentHomes| -> Vec<String> {
            Agent::Claude
                .sessions(homes, Path::new(folder), LISTED)
                .into_iter()
                .map(|s| s.title)
                .collect()
        };
        assert_eq!(titles(&AgentHomes::new(home.path(), &env)), ["Work"]);
        assert!(titles(&homes(home.path())).is_empty());
    }

    #[test]
    fn missing_folders_give_no_sessions() {
        let home = tempfile::tempdir().unwrap();
        let folder = Path::new("/work/rad");
        assert!(
            Agent::Claude
                .sessions(&homes(home.path()), folder, LISTED)
                .is_empty()
        );
        assert!(
            Agent::Codex
                .sessions(&homes(home.path()), folder, LISTED)
                .is_empty()
        );
    }

    const BUILT_IN: [&str; 3] = ["claude", "codex", "opencode"];

    #[test]
    fn opencode_is_built_in_without_a_list_of_sessions() {
        assert_eq!(
            Agent::OpenCode.command("opencode"),
            ShellCommand {
                name: "OpenCode".into(),
                command: "opencode".into(),
                icon: Some("opencode".into()),
            }
        );
        assert!(Agent::Claude.lists_sessions() && Agent::Codex.lists_sessions());
        assert!(!Agent::OpenCode.lists_sessions());
        let home = tempfile::tempdir().unwrap();
        let folder = Path::new("/work/rad");
        assert!(
            Agent::OpenCode
                .sessions(&homes(home.path()), folder, LISTED)
                .is_empty()
        );
    }

    #[test]
    fn antigravity_is_built_in_without_a_list_of_sessions() {
        assert_eq!(
            Agent::ALL,
            [
                Agent::Claude,
                Agent::Codex,
                Agent::OpenCode,
                Agent::Antigravity
            ]
        );
        assert_eq!(
            Agent::Antigravity.command("agy"),
            ShellCommand {
                name: "Antigravity".into(),
                command: "agy".into(),
                icon: Some("agy".into()),
            }
        );
        assert!(!Agent::Antigravity.lists_sessions());
        let home = tempfile::tempdir().unwrap();
        assert!(
            Agent::Antigravity
                .sessions(&homes(home.path()), Path::new("/work/rad"), LISTED)
                .is_empty()
        );
        let past = PastSession {
            id: "0a-1".into(),
            title: "Fix it".into(),
            modified: UNIX_EPOCH,
        };
        assert_eq!(
            Agent::Antigravity.resume("agy", &past).command,
            "agy --conversation 0a-1"
        );
    }

    #[test]
    fn an_opencode_entry_of_config_is_not_shown_twice() {
        let command = |name: &str, command: &str| ShellCommand {
            name: name.into(),
            command: command.into(),
            icon: None,
        };
        let config = [
            command("OpenCode", " opencode"),
            command("Ask", "opencode run hello"),
        ];
        assert_eq!(extra_commands(&config, &BUILT_IN), [config[1].clone()]);
    }

    #[test]
    fn ages_read_now_minutes_hours_days() {
        let now = SystemTime::now();
        let ago = |secs| now - Duration::from_secs(secs);
        assert_eq!(age(now, ago(30)), "now");
        assert_eq!(age(now, ago(5 * 60 + 10)), "5 min");
        assert_eq!(age(now, ago(3 * 3600 + 100)), "3 h");
        assert_eq!(age(now, ago(2 * 86400 + 100)), "2 d");
        assert_eq!(age(now, now + Duration::from_secs(60)), "now");
    }

    #[test]
    fn claude_and_codex_entries_of_config_are_not_shown_twice() {
        let command = |name: &str, command: &str| ShellCommand {
            name: name.into(),
            command: command.into(),
            icon: None,
        };
        let config = [
            command("Claude", "claude"),
            command("Codex", " codex "),
            command("Resume", "claude --resume"),
            command("Tests", "cargo test"),
        ];
        assert_eq!(
            extra_commands(&config, &BUILT_IN),
            [config[2].clone(), config[3].clone()]
        );
    }

    #[test]
    fn extra_commands_skip_only_the_agents_own_commands() {
        let command = |name: &str, command: &str| ShellCommand {
            name: name.into(),
            command: command.into(),
            icon: None,
        };
        let config = [
            command("Clauded", "clauded"),
            command("Claude", "claude"),
            command("Tests", "cargo test"),
        ];
        assert_eq!(
            extra_commands(&config, &["clauded", "codex", "opencode"]),
            [config[1].clone(), config[2].clone()]
        );
    }

    #[test]
    fn a_custom_command_starts_and_resumes_the_agent() {
        let past = PastSession {
            id: "0a-1".into(),
            title: "Fix it".into(),
            modified: UNIX_EPOCH,
        };
        let start = Agent::Claude.command("clauded");
        assert_eq!(
            (
                start.name.as_str(),
                start.command.as_str(),
                start.icon.as_deref()
            ),
            ("Claude", "clauded", Some("claude"))
        );
        assert_eq!(
            Agent::Claude.resume("claude --model opus", &past).command,
            "claude --model opus --resume 0a-1"
        );
        assert_eq!(
            Agent::Codex.resume("~/bin/codex2", &past).command,
            "~/bin/codex2 resume 0a-1"
        );
        assert_eq!(
            Agent::OpenCode.resume("oc", &past).command,
            "oc --session 0a-1"
        );
    }

    #[test]
    fn a_resumed_session_runs_the_agent_with_its_id_and_title() {
        let past = PastSession {
            id: "0a-1".into(),
            title: "Pull button".into(),
            modified: UNIX_EPOCH,
        };
        let claude = Agent::Claude.resume("claude", &past);
        assert_eq!(claude.command, "claude --resume 0a-1");
        assert_eq!(claude.name, "Pull button");
        assert_eq!(claude.icon.as_deref(), Some("claude"));
        assert_eq!(
            Agent::Codex.resume("codex", &past).command,
            "codex resume 0a-1"
        );
        let odd = PastSession {
            id: "a b".into(),
            ..past
        };
        assert_eq!(
            Agent::Codex.resume("codex", &odd).command,
            "codex resume 'a b'"
        );
        assert_eq!(Agent::Codex.command("codex").command, "codex");
        assert_eq!(
            Agent::OpenCode.resume("opencode", &odd).command,
            "opencode --session 'a b'"
        );
    }
}

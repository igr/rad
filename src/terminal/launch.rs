//! Builds the command string handed to the terminal component.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::platform::is_env_name;

/// POSIX single-quote quoting: the result is one word for `/bin/sh`.
pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@%+,".contains(&b))
    {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Splits a command line into words: whitespace separates, single quotes are literal,
/// double quotes allow `\"` and `\\`, and a backslash escapes the next character outside quotes.
pub fn split_args(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => cur.push(ch),
                        None => return Err("unterminated single quote".into()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ ('"' | '\\')) => cur.push(ch),
                            Some(ch) => {
                                cur.push('\\');
                                cur.push(ch);
                            }
                            None => return Err("unterminated double quote".into()),
                        },
                        Some(ch) => cur.push(ch),
                        None => return Err("unterminated double quote".into()),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(ch) => cur.push(ch),
                    None => return Err("trailing backslash".into()),
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

/// Inverse of [`split_args`] for display and editing.
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| shell_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The arguments and the `KEY=value` environment entries of a saved command, as typed.
pub fn parse_args_and_env(
    args: &str,
    env: &str,
) -> Result<(Vec<String>, BTreeMap<String, String>), String> {
    let args = split_args(args).map_err(|e| format!("arguments: {e}"))?;
    let mut vars = BTreeMap::new();
    for entry in split_args(env).map_err(|e| format!("environment: {e}"))? {
        match entry.split_once('=') {
            Some((k, v)) if is_env_name(k) => {
                vars.insert(k.to_string(), v.to_string());
            }
            _ => {
                return Err(format!(
                    "environment entry “{entry}” must look like KEY=value."
                ));
            }
        }
    }
    Ok((args, vars))
}

/// A resolved launch: either the user's login shell or a program with arguments.
#[derive(Clone, Debug, PartialEq)]
pub enum LaunchSpec {
    LoginShell {
        shell: PathBuf,
    },
    Program {
        executable: PathBuf,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        /// Receives the program's exit status as decimal text when it ends.
        status_file: Option<PathBuf>,
    },
}

/// Command string for the terminal component.
///
/// On macOS Ghostty runs it as `bash -c "exec -l <command>"`, so it must be one program
/// invocation in shell syntax. A login shell is passed as a bare absolute path and becomes a
/// login shell. A program starts through `/usr/bin/env` (which takes the login `-` and the
/// environment overrides) and, to record its exit status, through a non-login `/bin/sh`.
pub fn terminal_command(spec: &LaunchSpec) -> String {
    match spec {
        LaunchSpec::LoginShell { shell } => shell.display().to_string(),
        LaunchSpec::Program {
            executable,
            args,
            env,
            status_file,
        } => {
            let mut program = vec![shell_quote(&executable.display().to_string())];
            program.extend(args.iter().map(|a| shell_quote(a)));
            let mut words = vec!["/usr/bin/env".to_string()];
            words.extend(env.iter().map(|(k, v)| shell_quote(&format!("{k}={v}"))));
            match status_file {
                Some(status) => {
                    let script = format!(
                        "{}; printf '%s' \"$?\" > {}",
                        program.join(" "),
                        shell_quote(&status.display().to_string())
                    );
                    words.extend(["/bin/sh".into(), "-c".into(), shell_quote(&script)]);
                }
                None => words.extend(program),
            }
            words.join(" ")
        }
    }
}

/// Reads an exit status written by the wrapper from [`terminal_command`].
pub fn read_status_file(path: &Path) -> Option<i32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(shell_quote("claude"), "claude");
        assert_eq!(shell_quote("/usr/bin/env"), "/usr/bin/env");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote("$HOME;rm"), "'$HOME;rm'");
    }

    #[test]
    fn split_and_join_round_trip() {
        let cases: &[&[&str]] = &[
            &["--model", "opus", "--add-dir", "/tmp/with space"],
            &["it's", "a \"quote\"", "", "back\\slash", "héllo 🚀"],
        ];
        for case in cases {
            let args: Vec<String> = case.iter().map(|s| s.to_string()).collect();
            assert_eq!(split_args(&join_args(&args)).unwrap(), args);
        }
        assert_eq!(
            split_args("  a  'b c' \"d \\\" e\" f\\ g ").unwrap(),
            ["a", "b c", "d \" e", "f g"]
        );
        assert!(split_args("'open").is_err());
        assert!(split_args("\"open").is_err());
        assert_eq!(split_args("").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn launch_settings_text_reads_back_and_bad_entries_are_named() {
        let args: Vec<String> = ["--model", "opus", "a b", "it's"]
            .map(String::from)
            .to_vec();
        let mut env = BTreeMap::new();
        env.insert("A_1".to_string(), "x y".to_string());
        env.insert("EMPTY".to_string(), String::new());
        env.insert("URL".to_string(), "a=b".to_string());
        let entries: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(
            parse_args_and_env(&join_args(&args), &join_args(&entries)),
            Ok((args, env))
        );
        for bad in ["=x", "A-B=1", "NOEQ"] {
            let e = parse_args_and_env("", bad).unwrap_err();
            assert_eq!(
                e,
                format!("environment entry “{bad}” must look like KEY=value.")
            );
        }
        assert!(
            parse_args_and_env("'open", "")
                .unwrap_err()
                .starts_with("arguments: ")
        );
        assert!(
            parse_args_and_env("", "'open")
                .unwrap_err()
                .starts_with("environment: ")
        );
    }

    #[test]
    fn login_shell_is_bare_path() {
        let spec = LaunchSpec::LoginShell {
            shell: PathBuf::from("/opt/homebrew/bin/fish"),
        };
        assert_eq!(terminal_command(&spec), "/opt/homebrew/bin/fish");
    }

    /// Runs the generated string the way Ghostty does on macOS (`bash -c "exec -l <command>"`)
    /// to prove the program sees exact arguments and the exit status is recorded.
    #[test]
    fn program_command_survives_ghosttys_macos_login_wrapper() {
        let dir = tempfile::tempdir().unwrap();
        let status = dir.path().join("status file");
        let mut env = BTreeMap::new();
        env.insert("RAD_TEST".to_string(), "x y'z".to_string());
        let args = vec![
            "-c".to_string(),
            "printf '%s|' \"$RAD_TEST\" \"$@\"; exit 3".to_string(),
            "sh".to_string(),
            "a b".to_string(),
            "it's".to_string(),
            "$HOME".to_string(),
            "".to_string(),
            "héllo 🚀".to_string(),
        ];
        let spec = LaunchSpec::Program {
            executable: PathBuf::from("/bin/sh"),
            args,
            env,
            status_file: Some(status.clone()),
        };
        let command = terminal_command(&spec);
        let out = Command::new("/bin/bash")
            .args(["--noprofile", "--norc", "-c"])
            .arg(format!("exec -l {command}"))
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "x y'z|a b|it's|$HOME||héllo 🚀|"
        );
        assert_eq!(read_status_file(&status), Some(3));
    }
}

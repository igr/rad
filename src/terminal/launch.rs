//! Builds the command string handed to the terminal component.

use std::path::PathBuf;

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

/// A resolved launch: the user's login shell, or a command that the login shell runs.
#[derive(Clone, Debug, PartialEq)]
pub enum LaunchSpec {
    LoginShell {
        shell: PathBuf,
    },
    /// The shell runs `command`, then a new login shell takes over, so the session stays a shell.
    ShellCommand {
        shell: PathBuf,
        command: String,
    },
}

/// Command string for the terminal component.
///
/// On macOS Ghostty runs it as `bash -c "exec -l <command>"`, so it must be one program
/// invocation in shell syntax, and the program becomes a login shell. A shell command adds
/// `-i` (the user's interactive config, such as aliases) and `-c`.
pub fn terminal_command(spec: &LaunchSpec) -> String {
    match spec {
        LaunchSpec::LoginShell { shell } => shell.display().to_string(),
        LaunchSpec::ShellCommand { shell, command } => {
            let shell = shell_quote(&shell.display().to_string());
            // A new line, not `;`: a comment or a trailing `;` or `&` in `command` stays harmless.
            let script = format!("{command}\nexec {shell} -l");
            format!("{shell} -i -c {}", shell_quote(&script))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::{Command, Stdio};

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
    fn a_shell_command_runs_in_the_login_shell() {
        let spec = LaunchSpec::ShellCommand {
            shell: PathBuf::from("/opt/homebrew/bin/fish"),
            command: "claude --resume".into(),
        };
        assert_eq!(
            terminal_command(&spec),
            "/opt/homebrew/bin/fish -i -c 'claude --resume\nexec /opt/homebrew/bin/fish -l'"
        );
    }

    /// Runs the generated string the way Ghostty does on macOS (`bash -c "exec -l <command>"`),
    /// with bash, zsh and (when installed) fish. The command runs in a login shell, and a new
    /// login shell follows it: also when the command fails, ends with `;` or has a comment.
    #[test]
    fn a_login_shell_follows_the_command_through_ghosttys_wrapper() {
        let shells = [
            (
                "/bin/bash",
                ".bash_profile",
                "echo login >> \"$HOME/logins\"\n",
            ),
            ("/bin/zsh", ".zprofile", "echo login >> \"$HOME/logins\"\n"),
            (
                "/opt/homebrew/bin/fish",
                ".config/fish/config.fish",
                "status is-login; and echo login >> $HOME/logins\n",
            ),
        ];
        let commands = [
            r#"printf '%s' "a b" > out"#,
            "nosuchcmd-rad-test",
            "printf x >> marks # a note",
            "printf y >> marks;",
        ];
        for (shell, profile, line) in shells {
            if !Path::new(shell).exists() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path();
            let profile = home.join(profile);
            std::fs::create_dir_all(profile.parent().unwrap()).unwrap();
            std::fs::write(&profile, line).unwrap();
            let logins =
                || std::fs::read_to_string(home.join("logins")).map_or(0, |t| t.lines().count());
            for command in commands {
                let before = logins();
                let spec = LaunchSpec::ShellCommand {
                    shell: PathBuf::from(shell),
                    command: command.into(),
                };
                let out = Command::new("/bin/bash")
                    .args(["--noprofile", "--norc", "-c"])
                    .arg(format!("exec -l {}", terminal_command(&spec)))
                    .env_clear()
                    .env("HOME", home)
                    .env("PATH", "/usr/bin:/bin")
                    .current_dir(home)
                    .stdin(Stdio::null())
                    .output()
                    .unwrap();
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert_eq!(logins(), before + 2, "{shell}: {command}: {stderr}");
            }
            let read = |f: &str| std::fs::read_to_string(home.join(f)).unwrap();
            assert_eq!(read("out"), "a b", "{shell}");
            assert_eq!(read("marks"), "xy", "{shell}");
        }
    }

    #[test]
    fn login_shell_is_bare_path() {
        let spec = LaunchSpec::LoginShell {
            shell: PathBuf::from("/opt/homebrew/bin/fish"),
        };
        assert_eq!(terminal_command(&spec), "/opt/homebrew/bin/fish");
    }
}

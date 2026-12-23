//! Builds the command string handed to the terminal component.

use std::path::{Path, PathBuf};
use std::process::Command;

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
/// `-i` (the user's interactive config, such as aliases) and `-c`. Before the command the shell
/// runs its prompt hooks, as before a prompt, so direnv loads the project's `.envrc`. The login
/// shell after the command starts without direnv's `DIRENV_WATCHES`: direnv then loads `.envrc`
/// again at its first prompt, after its login profile has set `PATH`.
pub fn terminal_command(spec: &LaunchSpec) -> String {
    match spec {
        LaunchSpec::LoginShell { shell } => shell_quote(&shell.display().to_string()),
        LaunchSpec::ShellCommand {
            shell: path,
            command,
        } => {
            let shell = shell_quote(&path.display().to_string());
            // New lines, not `;` or `&&`: a hook that fails does not stop the command, and a
            // comment or a trailing `;` or `&` in `command` stays harmless.
            let script = match prompt_hooks(path) {
                Some(hooks) => {
                    format!("{hooks}\n{command}\nexec /usr/bin/env -u DIRENV_WATCHES {shell} -l")
                }
                None => format!("{command}\nexec {shell} -l"),
            };
            format!("{shell} -i -c {}", shell_quote(&script))
        }
    }
}

/// A command that prints, as `env -0` does, the environment that a command of a terminal in
/// `folder` gets: the interactive login shell runs its prompt hooks there first, as in
/// `terminal_command`. A NUL comes first, so what the shell prints before it, such as fish's
/// greeting and its folder sequence without a new line, cannot hide the first variable.
pub fn folder_environment_command(shell: &Path, folder: &Path) -> Command {
    let print = "/usr/bin/printf '\\0'\n/usr/bin/env -0";
    let script = match prompt_hooks(shell) {
        Some(hooks) => format!("{hooks}\n{print}"),
        None => print.into(),
    };
    let mut command = Command::new(shell);
    command
        .args(["-l", "-i", "-c", &script])
        .current_dir(folder);
    command
}

/// The line that runs the prompt hooks of `shell` (fish, zsh or bash, by its file name) as the
/// shell runs them before a prompt. Other shells have none. In zsh, `always` clears an error of a
/// hook, which would end the whole script, and `-` keeps `NO_UNSET` from failing on no hooks. In
/// bash, `+` keeps `set -u` in bash 3.2 from failing on no `PROMPT_COMMAND`.
fn prompt_hooks(shell: &Path) -> Option<&'static str> {
    match shell.file_name()?.to_str()? {
        "fish" => Some("emit fish_prompt"),
        "zsh" => Some(
            "for __rad_hook in precmd ${precmd_functions-}; do { (( $+functions[$__rad_hook] )) && $__rad_hook; } always { TRY_BLOCK_ERROR=0; }; done; unset __rad_hook",
        ),
        "bash" => Some(
            r#"for __rad_hook in ${PROMPT_COMMAND[@]+"${PROMPT_COMMAND[@]}"}; do eval "$__rad_hook"; done; unset __rad_hook"#,
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::Duration;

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
            "/opt/homebrew/bin/fish -i -c 'emit fish_prompt\nclaude --resume\nexec /usr/bin/env -u DIRENV_WATCHES /opt/homebrew/bin/fish -l'"
        );
    }

    /// The environment of a folder is what a command in a terminal there gets: the shell runs its
    /// prompt hooks in that folder first, as direnv needs.
    #[test]
    fn the_environment_of_a_folder_has_what_its_prompt_hooks_set_there() {
        let cases = [
            (
                "/bin/bash",
                ".bash_profile",
                "PROMPT_COMMAND='export CLAUDE_CONFIG_DIR=$PWD/claude'\n",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "precmd() { export CLAUDE_CONFIG_DIR=$PWD/claude }\n",
            ),
            (
                "/opt/homebrew/bin/fish",
                ".config/fish/config.fish",
                "function h --on-event fish_prompt; set -gx CLAUDE_CONFIG_DIR $PWD/claude; end\n",
            ),
        ];
        for (shell, config, text) in cases {
            if !Path::new(shell).exists() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().canonicalize().unwrap();
            std::fs::create_dir_all(home.join(".cache/fish/generated_completions")).unwrap();
            let config = home.join(config);
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            std::fs::write(&config, text).unwrap();
            let folder = home.join("project");
            std::fs::create_dir(&folder).unwrap();
            let mut command = folder_environment_command(Path::new(shell), &folder);
            command
                .env_clear()
                .env("HOME", &home)
                .env("PATH", "/usr/bin:/bin");
            let env = crate::platform::environment_of(command, Duration::from_secs(20)).unwrap();
            let expected = folder.join("claude").display().to_string();
            assert_eq!(env.get("CLAUDE_CONFIG_DIR"), Some(&expected), "{shell}");
        }
    }

    #[test]
    fn another_shell_gets_no_hook_line() {
        let spec = LaunchSpec::ShellCommand {
            shell: PathBuf::from("/bin/sh"),
            command: "make".into(),
        };
        assert_eq!(
            terminal_command(&spec),
            "/bin/sh -i -c 'make\nexec /bin/sh -l'"
        );
    }

    /// Runs the string of `spec` in `home` the way Ghostty does on macOS
    /// (`bash -c "exec -l <command>"`), with only `HOME` and a short `PATH`. Gives stderr.
    /// fish's first prompt starts a man page parser that outlives the test, unless this
    /// folder exists.
    fn run_like_ghostty(spec: &LaunchSpec, home: &Path) -> String {
        std::fs::create_dir_all(home.join(".cache/fish/generated_completions")).unwrap();
        let out = Command::new("/bin/bash")
            .args(["--noprofile", "--norc", "-c"])
            .arg(format!("exec -l {}", terminal_command(spec)))
            .env_clear()
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .current_dir(home)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// The shell runs its prompt hooks before the command, as before a prompt: a hook that exports
    /// a variable gives it to the command. A hook that fails does not stop the command.
    #[test]
    fn prompt_hooks_run_before_the_command() {
        let cases = [
            (
                "/bin/bash",
                ".bash_profile",
                "PROMPT_COMMAND='export RAD_HOOK=ran'\n",
                "ran",
            ),
            (
                "/bin/bash",
                ".bash_profile",
                "PROMPT_COMMAND='nosuchcmd-rad-hook'\n",
                "",
            ),
            (
                "/opt/homebrew/bin/bash",
                ".bash_profile",
                "PROMPT_COMMAND=(true 'export RAD_HOOK=ran')\n",
                "ran",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "h() { export RAD_HOOK=ran }\nprecmd_functions+=(h)\n",
                "ran",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "precmd() { export RAD_HOOK=ran }\n",
                "ran",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "a() { export RAD_HOOK=a }\nb() { export RAD_HOOK=${RAD_HOOK}b }\nprecmd_functions+=(a b)\n",
                "ab",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "precmd() { echo ${nosuch?oops} }\n",
                "",
            ),
            (
                "/bin/zsh",
                ".zshrc",
                "setopt NO_UNSET\nprecmd() { export RAD_HOOK=ran }\n",
                "ran",
            ),
            (
                "/opt/homebrew/bin/fish",
                ".config/fish/config.fish",
                "function h --on-event fish_prompt; set -gx RAD_HOOK ran; end\n",
                "ran",
            ),
        ];
        for (shell, config, text, expected) in cases {
            if !Path::new(shell).exists() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path();
            let config = home.join(config);
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            std::fs::write(&config, text).unwrap();
            let spec = LaunchSpec::ShellCommand {
                shell: PathBuf::from(shell),
                command: r#"printf %s "$RAD_HOOK" > hook"#.into(),
            };
            let stderr = run_like_ghostty(&spec, home);
            let hook = std::fs::read_to_string(home.join("hook"));
            assert_eq!(
                hook.as_deref().ok(),
                Some(expected),
                "{shell}: {text}: {stderr}"
            );
        }
    }

    /// macOS's bash 3.2 with `set -u` and no `PROMPT_COMMAND` prints no error above the command.
    #[test]
    fn bash_with_set_u_and_no_prompt_command_prints_no_error() {
        let shell = "/bin/bash";
        if !Path::new(shell).exists() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        std::fs::write(home.join(".bash_profile"), "set -u\n").unwrap();
        let spec = LaunchSpec::ShellCommand {
            shell: PathBuf::from(shell),
            command: "echo ran > hook".into(),
        };
        let stderr = run_like_ghostty(&spec, home);
        let hook = std::fs::read_to_string(home.join("hook"));
        assert_eq!(hook.as_deref().ok(), Some("ran\n"), "{stderr}");
        assert!(!stderr.contains("unbound variable"), "{stderr}");
    }

    /// The hooks may load direnv. The login shell after the command does not get
    /// `DIRENV_WATCHES` from them, so direnv loads `.envrc` again at its first prompt, after its
    /// login profile has set `PATH`.
    #[test]
    fn the_login_shell_after_the_command_has_no_direnv_watches() {
        let cases = [
            (
                "/bin/bash",
                ".bash_profile",
                "PROMPT_COMMAND='export DIRENV_WATCHES=x'\necho \"w=$DIRENV_WATCHES\" >> \"$HOME/watches\"\n",
            ),
            (
                "/bin/zsh",
                ".zprofile",
                "precmd() { export DIRENV_WATCHES=x }\necho \"w=$DIRENV_WATCHES\" >> \"$HOME/watches\"\n",
            ),
            (
                "/opt/homebrew/bin/fish",
                ".config/fish/config.fish",
                "function h --on-event fish_prompt; set -gx DIRENV_WATCHES x; end\nstatus is-login; and echo \"w=$DIRENV_WATCHES\" >> $HOME/watches\n",
            ),
        ];
        for (shell, profile, text) in cases {
            if !Path::new(shell).exists() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path();
            let profile = home.join(profile);
            std::fs::create_dir_all(profile.parent().unwrap()).unwrap();
            std::fs::write(&profile, text).unwrap();
            let spec = LaunchSpec::ShellCommand {
                shell: PathBuf::from(shell),
                command: "true".into(),
            };
            let stderr = run_like_ghostty(&spec, home);
            let watches = std::fs::read_to_string(home.join("watches"));
            assert_eq!(
                watches.as_deref().ok(),
                Some("w=\nw=\n"),
                "{shell}: {stderr}"
            );
        }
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
                let stderr = run_like_ghostty(&spec, home);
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

    /// A login shell whose path has a space starts: the path is one word for bash.
    #[test]
    fn a_login_shell_whose_path_has_a_space_starts() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let shell = home.join("my shells/sh");
        std::fs::create_dir_all(shell.parent().unwrap()).unwrap();
        std::fs::write(&shell, "#!/bin/sh\necho started > \"$HOME/out\"\n").unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let stderr = run_like_ghostty(&LaunchSpec::LoginShell { shell }, home);
        let out = std::fs::read_to_string(home.join("out"));
        assert_eq!(out.as_deref().ok(), Some("started\n"), "{stderr}");
    }
}

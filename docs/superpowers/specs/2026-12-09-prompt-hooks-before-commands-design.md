# Prompt hooks before a command

Date: 2026-12-09. A small change: the owner chose approach A.

## Why

RAD starts an agent, a resume, Start Again, a justfile ▶ and a `shell_commands` entry as `<shell> -i -c '<command>\nexec <shell> -l'`. The shell runs the command before it shows its first prompt, so the hooks that run on a prompt do not run first. direnv loads a project's `.envrc` from such a hook. So Claude in `~/prj/red` started without the token of `~/prj/red/.envrc`. In iTerm a prompt comes first, so direnv loads it.

Goal: before the command, the shell runs its prompt hooks, as if a prompt came first. The command then gets the environment that it gets when you type it in a terminal.

Not in scope: the Terminal button (a login shell shows its prompt), the Ctrl-C limit, a new setting, and code only for direnv, except one line for the shell after the command (below).

## Approaches

- **A. Run the prompt hooks before the command (chosen).** Everything that a first prompt does runs: direnv, and any other tool that hooks the prompt.
- B. Run only direnv's hook, if it is loaded. Other tools that hook the prompt stay unloaded, and RAD depends on direnv's internal function names.
- C. Type the command into a normal shell, as iTerm does. The command shows at the prompt and goes into the shell's history, and RAD must wait for the first prompt. A bigger change.

## Design

`terminal_command` (`src/terminal/launch.rs`) puts one line before the command. The shell's file name selects the line:

- fish: `emit fish_prompt`
- zsh: `for __rad_hook in precmd ${precmd_functions-}; do { (( $+functions[$__rad_hook] )) && $__rad_hook; } always { TRY_BLOCK_ERROR=0; }; done; unset __rad_hook`
- bash: `for __rad_hook in "${PROMPT_COMMAND[@]}"; do eval "$__rad_hook"; done; unset __rad_hook`
- another shell: no line.

The script becomes `<hooks>\n<command>\nexec /usr/bin/env -u DIRENV_WATCHES <shell> -l`; another shell keeps `<command>\nexec <shell> -l`. A new line, not `&&`: when a hook fails, the command still runs.

The shell after the command (the owner's choice after the review, 2026-12-09): the hooks load direnv in the `-c` shell, and the login shell after the command gets that state. Its login profile puts the system folders first in `PATH`, and direnv sees `.envrc` as loaded, so the project's `PATH` entries came last there. Without `DIRENV_WATCHES`, direnv loads `.envrc` again at that shell's first prompt, and they come first.

Sandbox check (2026-12-09), with direnv 2.37.1 and a whitelisted `.envrc`: without the line the variable was empty in fish 4.9.3, `/bin/zsh`, `/bin/bash` 3.2 and bash 5.3; with the line it was set.

What the user sees:

- direnv's "loading" and "export" lines at the top of the session, as in a terminal.
- In fish, the first prompt event also runs fish's own first-prompt setup. fish's greeting, which is on by default (`set -U fish_greeting` turns it off), shows above the command, and again when the next shell starts. Key bindings and the folder report (OSC 7) are set up early and show nothing.
- An error of a hook shows above the command.
- direnv's lines again at the first prompt of the shell after the command.

## Tests and docs

- Unit test in `launch.rs`, through Ghostty's wrapper as the existing test does: for fish, zsh and bash (each when installed), the shell's config in a scratch HOME adds a prompt hook that exports a variable; the command writes the variable to a file, and the file has the value. The expected string of `a_shell_command_runs_in_the_login_shell` gets the fish line. After the review: `the_login_shell_after_the_command_has_no_direnv_watches`, where a hook exports `DIRENV_WATCHES` and the login shell after the command does not have it.
- Manual check #236: in a project with an allowed `.envrc` that exports a variable, a `shell_commands` entry `printenv <variable>` started from the New Session page prints the value.
- `docs/setup.md`: the sentence on how a command runs names the prompt hooks and direnv. `docs/progress.md`: a section.

Left to the builder: the name of the helper that gives the line, and the shape of the test.

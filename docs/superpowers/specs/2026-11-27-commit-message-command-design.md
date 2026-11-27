# Generate the commit message with a command (design)

Date: 2026-11-27. Short design; waiting for the owner's approval.

## Intent

The owner wants the commit message written by a tool such as Codex. Review gets a button that runs a command the owner sets in `config.json`, and the command's output becomes the commit message.

## What gets built

- **Button.** "Generate" (with a sparkle icon), on the left of the row with Stage and Commit, in Uncommitted mode. Enabled when the command is set, at least one file is checked, and it is not already running. While it runs it shows "Generating…". Without a command its tooltip says to set `commit_message` in `config.json`.
- **Config.** A new section in `config.json`, like a language server entry:
  ```json
  "commit_message": { "command": "~/bin/commit-message.sh", "args": [] }
  ```
  `command` is a path (`~` allowed) or a name on the login shell's `PATH` (so `codex` is found after a Finder start too). The section is missing by default. It applies when the window becomes active, like the other keys.
- **What the command gets.** It runs in the worktree folder with the login shell's environment. Its input (stdin) is the diff of the checked files as Commit would commit them: each file as it is on disk against HEAD, new files as additions, deletions as deletions. The diff is cut at 200 KB with a note. RAD reads it with the private index copy, so reading writes nothing. The environment also has `RAD_WORKTREE` (the folder) and `RAD_FILES` (the checked files, one per line).
- **What RAD takes back.** The command's output (stdout), trimmed, replaces the text in the message box. Exit code not 0, an empty output, or more than 2 minutes: the message box stays as it is, and the error (stderr, first 8 lines) shows under the buttons. The command can be cancelled only by that time limit.
- **Example script** in the repo, `scripts/commit-message-codex.sh`: it runs `codex exec --ephemeral --sandbox read-only -o <temp file> "<prompt>"` with the diff piped in, and prints the temp file. The prompt asks for a summary line of at most 72 characters, a blank line, and short bullet points, and nothing else.

## Non-goals

A built-in AI client or API keys in RAD; streaming the text while it is written; generating without checked files.

## Anti-goals

- RAD writes to Git or changes files while it generates.
- The owner's typed message is lost when the command fails.
- A command that never ends blocks Review.

## Approaches

1. **The diff on stdin, the message on stdout (chosen).** A script stays a few lines long, and any tool that reads stdin works.
2. **Only the file list; the script runs Git itself.** Each script must know Git's states (staged, untracked, deleted). Rejected: more work for every script.

## Calls made while writing (the owner can change them)

- The button name "Generate", left of Stage and Commit.
- A missing command keeps the button visible but disabled, with a tooltip.
- The output replaces the message box text (not appended).
- A 2-minute time limit; a 200 KB diff limit.
- The example script uses Codex with a read-only sandbox and does not save the session.

## Left to the builder

Module layout (for example the diff and the run in `src/review/message.rs`), how the time limit kills the process, the exact prompt wording, tests (the diff of the checked files on a temporary repository: changed, new, deleted and renamed files, unborn HEAD; a command's output, a failing command, an empty output and a time-out; reading the config section), and manual checks.

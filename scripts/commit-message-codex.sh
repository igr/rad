#!/bin/sh
# RAD commit_message command: reads a diff on stdin and prints a commit message, using Codex.
# Set it in config.json: "commit_message": { "command": "/path/to/rad/scripts/commit-message-codex.sh" }
set -eu
out=$(mktemp)
err=$(mktemp)
trap 'rm -f "$out" "$err"' EXIT
if ! codex exec --ephemeral --sandbox read-only --skip-git-repo-check --color never -o "$out" \
  "Write a Git commit message for the diff in <stdin>. First line: a summary of at most 72 characters. Then a blank line and short bullet points. Print only the message." \
  >/dev/null 2>"$err"; then
  # Codex starts its output with a banner; the error is at the end.
  tail -n 8 "$err" >&2
  exit 1
fi
cat "$out"

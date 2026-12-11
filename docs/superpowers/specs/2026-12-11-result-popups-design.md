# Results of Stage, Commit and Generate, and failed Terminal starts, as popups — design

Date: 2026-12-11. Approved by the owner.

## Intent

The owner wants the result of Commit ("Committed 3 files (abc1234).") to show as a popup, as the results of the other actions do: a green check when it worked, a red cross when it failed. Today Review shows it as text under the Stage and Commit buttons. The owner also asked which other inline messages should be popups. The only other one is the Terminal's red line when a session cannot start. The other inline messages show a state that lasts, so they stay: the save error inside Language Settings and Agent Settings (the dialog stays open on the value to fix), "No results." in the references panel, "Could not load the diff", the commit details that could not be read, the branch list while it loads, the missing project folder, and the language server's state.

## Behavior

- Stage and Commit that work show a popup with a green check that starts with the worktree's name, as the popups of Pull and Push do: "rad: Committed 3 files (abc1234).", "rad: Staged 2 files.".
- When Stage, Commit, Generate or Use the last commit's message fails, it opens the dialog that a failed Pull or Push opens: a red cross before the title, and the whole output under it, at most half the window high, scrolled to its end. The titles are "Stage failed in rad", "Commit failed in rad", "Generate failed in rad" and "Reading the last commit's message failed in rad".
- The popup and the dialog name the worktree where the action ran, also when another worktree shows by then.
- No text shows under the Stage and Commit buttons any more.
- When a Terminal session cannot start (its folder is missing, its project is gone, or the terminal could not start), a popup with a red cross shows the same text as the red line did. The red line with Dismiss under the tabs goes away.

## Approaches

1. **Failures in the red-cross dialog of the Git actions** (chosen). A hook or a command such as Codex often prints many lines. The dialog stays until you close it, scrolls, and opens at the end, where the error is.
2. **Failures in a red-cross popup.** A popup closes by itself after a few seconds and has little room, so a hook's output would be cut or gone before you read it.

## Left to the builder

- Review shares the failure dialog and the "name: text" popup text of the Git actions with Stage, Commit, Generate and the last message.
- The result per worktree and its scroll position go away, and with them `first_lines` and `last_lines`, which nothing else uses.
- The Terminal's start error, its red line and `project_error` go away.
- Docs: `docs/setup.md`, a manual check, outdated-text notes on older checks, and a section in `docs/progress.md`.

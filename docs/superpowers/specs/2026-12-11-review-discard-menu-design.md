# Discard, Unstage and a fuller menu in Review's list — design

Date: 2026-12-11. Approved by the owner ("Yes, build it").

## Intent

The owner reviews the changes that coding agents make. To throw a change away, they must use the Terminal today; Tower, Zed and IntelliJ do it with one click. From a list of UX ideas the owner chose "Discard + menu".

## Behavior

- A right-click on a row of Review's list opens a native menu. File rows had Copy Path and Open in Browse; now:
  - Unstaged file: Open in Browse, Discard Changes, —, Copy Path, Reveal in Finder.
  - Untracked file: Open in Browse, Discard, Add to .gitignore, —, Copy Path, Reveal in Finder.
  - Staged file: Open in Browse, Unstage, —, Copy Path, Reveal in Finder.
  - Conflicts, Branch commits and a commit's files: Open in Browse, —, Copy Path, Reveal in Finder.
  - A folder row: the item of its group (Discard Changes, Discard or Unstage) for all its files, —, Copy Path, Reveal in Finder.
  - The row of Staged, Unstaged or Untracked: Unstage All, Discard All, Discard All.
- Discard Changes: the working file goes back to its staged version (the index), which is HEAD when nothing is staged. The staged part of a file stays.
- Discard of an untracked file deletes it, and the folders that this leaves empty.
- Unstage (`git reset`): the index takes the file from HEAD again, also on a branch without commits; the working file stays. A rename unstages both names.
- Add to .gitignore adds a line that ignores exactly this file (`/path`, with `* ? [ \` and trailing spaces escaped) to the worktree's top `.gitignore`, which it creates when missing.
- No confirm dialog. A discard shows a note with a green check, "rad: Discarded 3 files.", with an Undo button. The note stays until it is closed.
- RAD keeps the discarded content in memory until then, with the file mode and symlinks. Undo puts back each file that is still as the discard left it. A file that changed since stays as it is, and a red-cross dialog names it. Closing the note or quitting RAD drops the Undo.
- Discard refuses, and changes nothing, a folder (such as an untracked repository inside this one) and more than 64 MB of files, which Undo would keep in memory. The items of folder and group rows leave out submodules and untracked folders.
- One write at a time: while Stage, Commit, Discard, Unstage, Add to .gitignore or Undo runs, the menus' write items are off, and Undo does nothing (its note stays).
- Notes: "rad: Unstaged 2 files.", "rad: Added path to .gitignore.", "rad: Put back 3 files.", "rad: Nothing to discard.". Failures open the red-cross dialog, such as "Discard failed in rad".

## Approaches

1. **Discard per group, with Undo in the note** (chosen). A file can be in Staged and Unstaged; Discard from Unstaged keeps the staged part. Undo replaces the confirm dialog.
2. **Discard takes the whole file back to HEAD** (Tower, IntelliJ), behind a confirm dialog. It throws staged work away too.

For the Undo data, memory (chosen) is the simplest; the 64 MB cap keeps it small. Blobs in `.git` or moving files to the Trash would need cleanup and more code.

## Left to the builder

- `src/review/discard.rs` (new): Discard, its Undo and the `.gitignore` line. `src/review/commit.rs`: Unstage.
- Review's writes (Stage, Commit and the new ones) share one helper that runs them in the background and reads the worktree again.
- Docs: `docs/setup.md`, manual check #249, a section in `docs/progress.md`.

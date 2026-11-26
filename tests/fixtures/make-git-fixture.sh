#!/bin/sh
# Creates disposable Git repositories covering the review states from the plan (section 11.2).
# Usage: make-git-fixture.sh <empty-or-missing-target-dir>
# Never point this at a real working repository. It does not read or write the user's Git config.
set -eu
TARGET=${1:?target directory required}
if [ -e "$TARGET" ] && [ -n "$(ls -A "$TARGET" 2>/dev/null)" ]; then
  echo "refusing to use non-empty directory: $TARGET" >&2
  exit 1
fi
mkdir -p "$TARGET"
TARGET=$(cd "$TARGET" && pwd -P)

export GIT_AUTHOR_NAME="VCR Fixture" GIT_AUTHOR_EMAIL="fixture@example.invalid"
export GIT_COMMITTER_NAME="VCR Fixture" GIT_COMMITTER_EMAIL="fixture@example.invalid"
export GIT_AUTHOR_DATE="2026-01-01T00:00:00Z" GIT_COMMITTER_DATE="2026-01-01T00:00:00Z"
export GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL="$TARGET/fixture.gitconfig"
: > "$GIT_CONFIG_GLOBAL"
g() { git -c init.defaultBranch=main -c protocol.file.allow=always -c core.autocrlf=false -C "$REPO" "$@"; }
init() { git -c init.defaultBranch=main init -q "$REPO"; }

# --- submodule source
REPO="$TARGET/subsource"
init
echo "sub v1" > "$REPO/readme.txt"
g add -A && g commit -qm "sub v1"
echo "sub v2" > "$REPO/readme.txt"
g commit -qam "sub v2"
SUB_V1=$(g rev-parse HEAD~1)

# --- main repository
REPO="$TARGET/repo"
init
mkdir -p "$REPO/src/pkg" "$REPO/docs"
printf 'line 1\nline 2\nline 3\nline 4\nline 5\n' > "$REPO/src/partial.txt"
printf 'keep me\n' > "$REPO/src/delete-staged.txt"
printf 'keep me too\n' > "$REPO/src/delete-unstaged.txt"
printf 'alpha\nbeta\ngamma\ndelta\nepsilon\nzeta\neta\ntheta\n' > "$REPO/src/old name.txt"
printf '#!/bin/sh\necho run\n' > "$REPO/run.sh"
printf '\000\001\002binary v1\377' > "$REPO/docs/image.bin"
printf 'h\303\251llo \344\270\226\347\225\214\n\360\237\232\200 rocket\n' > "$REPO/docs/unicode.txt"
g add -A
g submodule add -q "$TARGET/subsource" libs/sub
git -C "$REPO/libs/sub" checkout -q "$SUB_V1"
g add libs/sub
g commit -qm "initial"

# Partially staged: first edit staged, second edit only in the working tree.
printf 'line 1 staged\nline 2\nline 3\nline 4\nline 5\n' > "$REPO/src/partial.txt"
g add src/partial.txt
printf 'line 1 staged\nline 2\nline 3\nline 4\nline 5 unstaged\n' > "$REPO/src/partial.txt"
# Staged add and staged delete.
printf 'brand new\n' > "$REPO/src/added.txt"
g add src/added.txt
g rm -q src/delete-staged.txt
# Unstaged delete.
rm "$REPO/src/delete-unstaged.txt"
# Rename with content change (staged).
g mv "src/old name.txt" "src/new name.txt"
printf 'alpha\nbeta\ngamma CHANGED\ndelta\nepsilon\nzeta\neta\ntheta\n' > "$REPO/src/new name.txt"
g add "src/new name.txt"
# Mode-only change (staged).
chmod +x "$REPO/run.sh"
g add run.sh
# Binary change (unstaged).
printf '\000\001\002binary v2\377' > "$REPO/docs/image.bin"
# Submodule moved to a different commit (unstaged).
git -C "$REPO/libs/sub" checkout -q main
# Untracked files, including inside an untracked directory and odd names.
printf 'untracked\n' > "$REPO/notes.txt"
mkdir -p "$REPO/new dir/nested"
printf 'deep\n' > "$REPO/new dir/nested/deep file.txt"
printf 'tab\n' > "$REPO/tab	name.txt"

# --- linked worktree with its own change
g worktree add -q -b feature "$TARGET/repo-linked"
printf 'line 1\nline 2 from linked worktree\nline 3\nline 4\nline 5\n' > "$TARGET/repo-linked/src/partial.txt"

# --- unborn branch with staged and untracked files
REPO="$TARGET/unborn"
init
printf 'first file\n' > "$REPO/staged.txt"
g add staged.txt
printf 'not yet added\n' > "$REPO/untracked.txt"

# --- unmerged state
REPO="$TARGET/conflict"
init
printf 'base\n' > "$REPO/conflict.txt"
g add -A && g commit -qm base
g checkout -qb other
printf 'other side\n' > "$REPO/conflict.txt"
g commit -qam other
g checkout -q main
printf 'main side\n' > "$REPO/conflict.txt"
g commit -qam main
g merge -q other >/dev/null 2>&1 || true

# --- branch with its own commits; main moves on after the split
REPO="$TARGET/branch"
init
printf 'keep\n' > "$REPO/keep.txt"
printf 'one\ntwo\nthree\n' > "$REPO/change.txt"
printf 'r1\nr2\nr3\nr4\nr5\nr6\nr7\nr8\n' > "$REPO/rename-me.txt"
printf 'bye\n' > "$REPO/delete-me.txt"
g add -A && g commit -qm base
g checkout -qb feature
printf 'one\ntwo committed\nthree\n' > "$REPO/change.txt"
printf 'added on the branch\n' > "$REPO/added.txt"
g mv rename-me.txt renamed.txt
g rm -q delete-me.txt
g add -A && g commit -qm "feature 1"
printf 'one\ntwo committed\nthree\nfour committed\n' > "$REPO/change.txt"
g commit -qam "feature 2"
g checkout -q main
printf 'keep, changed on main\n' > "$REPO/keep.txt"
g commit -qam "main moves on"
g checkout -q feature
# Uncommitted work on top of the branch.
printf 'one\ntwo committed\nthree\nfour committed\nfive unstaged\n' > "$REPO/change.txt"
printf 'staged only\n' > "$REPO/staged.txt"
g add staged.txt
printf 'not added\n' > "$REPO/untracked.txt"
# Deleted by a branch commit, then created again and not added.
printf 'back again\n' > "$REPO/delete-me.txt"

echo "$TARGET"

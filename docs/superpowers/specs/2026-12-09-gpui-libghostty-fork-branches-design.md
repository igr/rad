# gpui-libghostty Fork: a Branch per Upstream Version — Design

Date: 2026-12-09. Approved by the owner.

## Intent

RAD uses the owner's fork of gpui-libghostty, `github.com/igr/gpui-libghostty`. The fork adds two
commits that upstream does not have. The owner wants to keep these changes as one exact set, put the
same set on each new upstream version with little work, and know what each change is for.

## Today

- Branch `rad-open-url` is the upstream tag `gpui-libghostty-v0.4.1-rc.1` (`5afeb51`) plus two
  commits:
  - `53ba76d` "fix(gpui-ghostty): open clicked links on macOS": 20 lines in
    `crates/gpui-ghostty/shim/ghostty_surface.m`. RAD needs it for ⌘-click on links and paths.
  - `12df025` "feat(gpui-ghostty): add Ghostty config lines after the colors with extra_config":
    about 100 lines in `crates/gpui-ghostty/src/terminal.rs`, and `README.md`. RAD needs it for the
    terminal padding of 8 points.
- `Cargo.toml` has `gpui-libghostty = "=0.4.1-rc.1"` and, in `[patch.crates-io]`, the fork at
  `rev = 12df025…`. Releases v17 to v20 pin `12df025`.
- Upstream released 0.4.1 (`abb9b93`, 2026-11-27). It adds one build fix (`43097e9`, standalone
  Command Line Tools). Both fork commits apply to it with no conflicts (tried in a scratch copy).
- RAD's `terminal::ghostty` uses the crate's `__private` items, so a new version can need changes
  there too.

## Goals

- The fork keeps RAD's changes as a short series of commits on an upstream tag. There is one branch
  per upstream version, named `rad/<upstream version>`, such as `rad/0.4.1`.
- A section "gpui-libghostty fork" in `docs/compatibility.md` lists:
  - each branch, its upstream tag, its top commit, and the RAD releases that pin it;
  - each change: what it does, why RAD needs it, the files it touches, and the tests and manual
    checks that cover it;
  - the steps to move to a new upstream version.
- First run now: branch `rad/0.4.1` is the tag `gpui-libghostty-v0.4.1` plus the two commits. RAD
  moves to it: `=0.4.1` and the new rev.

## Non-goals

- No patch files in RAD.
- No pull requests to upstream now. They can come later.
- No change to what the two commits do.

## Anti-goals

- Never delete, rebase, rename or force-push a fork branch that a RAD commit pins (`rad-open-url`,
  `rad/*`). A tagged release would stop building.

## Approaches

- A. A fork branch per upstream version. Chosen by the owner: one copy of the changes, and old
  releases still build.
- B. Patch files in RAD from `git format-patch`. RAD's history holds the changes, but two copies
  must stay the same.
- C. Pull requests to upstream. If accepted, the fork goes away. Slow and not in our control; it can
  come later, next to A.

## Decisions

- The owner chose A.
- My calls, which the owner can correct:
  - `rad-open-url` keeps its name. It is the 0.4.1-rc.1 branch, and the docs and history use that
    name.
  - The section goes in `docs/compatibility.md`, which already describes the fork. No new file.
  - The first run, to 0.4.1, is part of this work, before release 21. The upstream change is a
    9-line build fix.
  - Each push to the fork waits for the owner's OK.

## Left to the builder

- The wording of the docs section, and the other docs that name 0.4.1-rc.1
  (`THIRD_PARTY_NOTICES.md`, `docs/support-matrix.md`, the Terminal row in `docs/compatibility.md`).
- The checks for the move: the fork's tests, then RAD's `cargo fmt --check`, `cargo clippy
  --all-targets -- -D warnings` and `cargo test`, then a ⌘-click check and the padding check in a
  RAD Test copy.

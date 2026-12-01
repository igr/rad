# Commit Details Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A commit clicked in the Tree shows a details block (author, committer, dates, refs, full id, whole message) at the top of Review's left panel.

**Architecture:** `history::commit_details` reads the fields with one `git show -s`; `ReviewView` loads it beside the commit's files and draws the block above the list, in place of the title row.

**Tech Stack:** Rust 2024, gpui-kit 0.11, git CLI.

**Spec:** `docs/superpowers/specs/2026-12-01-commit-details-design.md`

## Global Constraints

- Date form: `--date=format-local:%e %B %Y at %H:%M:%S %Z`, leading space trimmed.
- Refs as in the Tree: `--decorate=short --decorate-refs=HEAD --decorate-refs=refs/heads/ --decorate-refs=refs/tags/`, shown with `history::ref_badges` and the Tree's colors.
- `--no-show-signature` (the owner's Git config signs commits).
- Labels exactly: `Author`, `Author Date`, `Committer`, `Committer Date`, `Refs`, `Commit Hash`.
- No new dependencies. Ask the owner before any commit.

## Review Focus

1. A message with blank lines, long lines or non-ASCII text: shown whole and wrapped (test `commit_details_show_who_when_the_refs_and_the_whole_message` uses a body and a non-ASCII name).
2. A commit with no ref names: no Refs line (view code; manual check).
3. Reading the details fails (a commit gone after a rewrite): the files' note says so; the block shows the error, no panic.
4. A narrow panel (160 px): labels stay whole, values end in "…".
5. A very long message: the block stops at half the panel and scrolls.

---

### Task 1: `history::commit_details`

**Files:** Modify `src/review/history.rs`.

**Interfaces:**
- Produces: `#[derive(Clone, Debug, PartialEq)] pub struct CommitDetails { pub id: String, pub author: String, pub author_date: String, pub committer: String, pub committer_date: String, pub refs: String, pub message: String }` and `pub fn commit_details(worktree: &Path, commit: &str) -> Result<CommitDetails>`.

- [ ] **Step 1: Failing test** `commit_details_show_who_when_the_refs_and_the_whole_message`: in a temp repo (git isolated from the user's config: `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`), commit `a.txt` with author `Ana Šimić <ana@example.invalid>` at `2026-11-30T10:45:48+01:00`, committer `Cid Committer <cid@example.invalid>` at `2026-11-30T12:34:15+01:00`, message `"Subject line\n\nBody line one.\nBody line two."`; tag `v1`; `update-ref refs/remotes/origin/main HEAD`. Assert: `id` is HEAD's full id; `author == "Ana Šimić <ana@example.invalid>"`; `committer == "Cid Committer <cid@example.invalid>"`; `refs == "HEAD -> main, tag: v1"`; `message == "Subject line\n\nBody line one.\nBody line two."`; both dates contain `" 2026 at "`, do not start with a space, and differ.
- [ ] **Step 2:** `cargo test -q commit_details` fails to compile (no `commit_details`).
- [ ] **Step 3:** Implement with the Global Constraints' options and `--format=%H%x1f%an <%ae>%x1f%ad%x1f%cn <%ce>%x1f%cd%x1f%D%x1f%B`; split the output into 7 parts (the message is the last, kept whole), trim the dates, trim the message's end.
- [ ] **Step 4:** `cargo test -q commit_details` passes.

### Task 2: The details block in Review

**Files:** Modify `src/review/view.rs`; docs `docs/setup.md` (Tree paragraph), `docs/progress.md`, `docs/manual-checks.md` (#88).

**Interfaces:**
- Consumes: `CommitDetails`, `commit_details` (Task 1); `history::ref_badges`, `RefKind`.
- Produces: `ShownCommit.details: Load<CommitDetails>`; `fn render_commit_details(&self, cx: &mut Context<Self>) -> Option<AnyElement>`; a shared `fn ref_badge(name: String, kind: RefKind, theme: &Theme, colors: &Colors) -> Div` used by the Tree and the block.

- [ ] **Step 1:** `show_commit` reads `commit_details` in its background task after `commit_changes`, and stores it in `details`. Remove `Row::CommitTitle` and `ShownCommit.title`.
- [ ] **Step 2:** Draw the block above the list in the left panel: an `id`, `max_h(relative(0.5))`, `overflow_y_scroll`, a bottom border; the six fields (label column of a fixed width, `text_xs`, muted, right-aligned; value `truncate`); Refs as wrapping badges, left out when empty; a separator; the message wrapped (`text_sm`). `Load::Failed` shows the error in the danger color.
- [ ] **Step 3:** `cargo clippy --all-targets && cargo test -q`: no warnings, all pass.
- [ ] **Step 4:** Docs: setup.md's Tree paragraph says the click also shows the commit's details above its files; progress.md section "Commit details (2026-12-01)"; manual check #88 (click a commit with refs and a body on `branch`; narrow list; a commit with no refs; a long message).
- [ ] **Step 5:** Ask the owner before committing.

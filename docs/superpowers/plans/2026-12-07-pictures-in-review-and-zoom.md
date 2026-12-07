# Pictures in Review and Zoom Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Review shows a changed picture file as its old and new pictures, and pictures in Browse and Review zoom with −, a Fit/percent button, + and ⌘= ⌘+ ⌘− ⌘0.

**Architecture:** A new shared module `src/app/picture.rs` holds the zoom model (`Zoom`), the picture element (checkerboard, Fit or a scale, scrolling) and the zoom buttons. Browse keeps a `Zoom` per tab and puts the buttons in its bar under the editor. Review reads both sides of a picture change as bytes (a working file or a Git blob, found with `browse_target`) on a background thread, shows them in a new `Preview::Pictures`, and puts the buttons in the line above the diff.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11 (gpui-fast 0.1.19): `gpui::Image::from_bytes`, `Image::use_render_image`, `Image::remove_asset`, `ImgResourceLoader`, `ImageFormat`.

**Spec:** `docs/superpowers/specs/2026-12-07-pictures-in-review-and-zoom-design.md`

## Global Constraints

- No commit without the owner's approval (`~/.claude/CLAUDE.md`: "Ask before committing to git."). The work stays uncommitted on branch `pictures-in-review-and-zoom` until the owner says so; then one commit with a subject-only, imperative message.
- Lines at most 100 columns. `cargo fmt --check` and `cargo clippy --all-targets` give nothing.
- Zoom steps, exactly: 10, 25, 50, 75, 100, 150, 200, 300, 400, 600, 800, 1200 and 1600%.
- Exact copy: "Fit"; a zoom as "150%"; "This picture is larger than 32 MB and is not shown."; "This picture cannot be shown." (Browse's text); a side label as `{side} · {width} × {height}`, with the side's name from `Category::sides()` as it is ("Index", "Working file", "HEAD", …).
- Icons: `IconName::Minus` and `IconName::Plus` (the kit embeds both).
- Docs in Simple Technical English. Manual checks are written but not run (the owner runs GUI checks, or says when they are away).

## Review Focus

1. A side that does not decode (a broken file, a Git LFS pointer): that side shows "This picture cannot be shown.", and the other side still shows. (GPUI's `img` fallback; manual check #197.)
2. A change selected while the last one's sides still load: the late reply is dropped (`load_preview` already compares `selection`), and the zoom is back at Fit. (Manual check #196.)
3. A refresh of the shown picture change (a file watcher event, ⌘R): the zoom stays and "Loading…" does not flash. (Manual check #197.)
4. Pictures of earlier changes leave GPUI's cache, so a walk through many pictures does not keep them all decoded. (Test in Task 4.)
5. An empty picture, or an area that is not painted yet: Fit's scale is 1, never 0 or NaN. (Test in Task 1.)

---

### Task 1: The zoom model and picture formats

**Files:**
- Create: `src/app/picture.rs` (declare `pub mod picture;` in `src/app/mod.rs`)
- Modify: `src/browse/document.rs` (next to `IMAGE_EXTENSIONS`)

**Interfaces:**
- Produces, in `crate::app::picture`:
  - `pub const ZOOM_STEPS: [f32; 13]` (the steps as scales: `0.1` … `16.`)
  - `#[derive(Clone, Copy, Debug, Default, PartialEq)] pub enum Zoom { #[default] Fit, Scale(f32) }`
  - `impl Zoom { pub fn scale(self, fit: f32) -> f32; pub fn zoom_in(self, fit: f32) -> Option<Zoom>; pub fn zoom_out(self, fit: f32) -> Option<Zoom>; pub fn toggled(self) -> Zoom; pub fn label(self) -> String }` — `fit` is the scale Fit uses; `None` means "at the end" (the button is grey).
  - `pub fn fit_scale(area: Size<Pixels>, picture: Size<Pixels>) -> f32`
  - `pub fn natural_size(decoded: Size<DevicePixels>, svg: bool) -> Size<Pixels>` (GPUI decodes an SVG at `SMOOTH_SVG_SCALE_FACTOR`, 2×)
- Produces, in `crate::browse::document`: `pub fn image_format(path: &Path) -> Option<ImageFormat>`

- [ ] **Step 1: Write the failing tests** in `src/app/picture.rs`:

```rust
#[test]
fn zoom_goes_from_fit_or_a_step_to_the_next_step() {
    assert_eq!(Zoom::Fit.zoom_in(0.37), Some(Zoom::Scale(0.5)));
    assert_eq!(Zoom::Fit.zoom_out(0.37), Some(Zoom::Scale(0.25)));
    assert_eq!(Zoom::Fit.zoom_in(1.), Some(Zoom::Scale(1.5)));
    assert_eq!(Zoom::Fit.zoom_out(1.), Some(Zoom::Scale(0.75)));
    assert_eq!(Zoom::Fit.zoom_in(0.5), Some(Zoom::Scale(0.75)));
    assert_eq!(Zoom::Scale(1.5).zoom_in(0.37), Some(Zoom::Scale(2.)));
    assert_eq!(Zoom::Scale(1.5).zoom_out(0.37), Some(Zoom::Scale(1.)));
    assert_eq!(Zoom::Scale(3.).scale(0.37), 3.);
    assert_eq!(Zoom::Fit.scale(0.37), 0.37);
}

#[test]
fn zoom_stops_at_10_and_1600_percent() {
    assert_eq!(Zoom::Scale(16.).zoom_in(1.), None);
    assert_eq!(Zoom::Scale(0.1).zoom_out(1.), None);
    assert_eq!(Zoom::Fit.zoom_out(0.05), None);
    assert_eq!(Zoom::Fit.zoom_in(0.05), Some(Zoom::Scale(0.1)));
}

#[test]
fn the_middle_button_shows_fit_or_the_zoom_and_switches_between_fit_and_100_percent() {
    assert_eq!(Zoom::Fit.label(), "Fit");
    assert_eq!(Zoom::Scale(1.5).label(), "150%");
    assert_eq!(Zoom::Scale(0.1).label(), "10%");
    assert_eq!(Zoom::Fit.toggled(), Zoom::Scale(1.));
    assert_eq!(Zoom::Scale(3.).toggled(), Zoom::Fit);
}

#[test]
fn fit_shrinks_a_picture_and_never_grows_it() {
    let s = |w: f32, h: f32| size(px(w), px(h));
    assert_eq!(fit_scale(s(400., 300.), s(800., 300.)), 0.5);
    assert_eq!(fit_scale(s(400., 300.), s(16., 16.)), 1.);
    // An empty picture, or an area that is not painted yet.
    assert_eq!(fit_scale(s(400., 300.), s(0., 0.)), 1.);
    assert_eq!(fit_scale(s(0., 0.), s(64., 64.)), 1.);
}

#[test]
fn an_svg_has_its_own_size_not_the_size_gpui_decodes() {
    let decoded = size(DevicePixels(64), DevicePixels(32));
    assert_eq!(natural_size(decoded, true), size(px(32.), px(16.)));
    assert_eq!(natural_size(decoded, false), size(px(64.), px(32.)));
}
```

And in `src/browse/document.rs` tests:

```rust
#[test]
fn every_picture_extension_has_a_format() {
    for ext in IMAGE_EXTENSIONS {
        assert!(image_format(Path::new(&format!("a.{ext}"))).is_some(), "{ext}");
    }
    assert_eq!(image_format(Path::new("a.JPG")), Some(ImageFormat::Jpeg));
    assert_eq!(image_format(Path::new("a.txt")), None);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --bin rad -- zoom_ the_middle_button fit_shrinks an_svg_has every_picture_extension`
Expected: compile errors: `Zoom`, `fit_scale`, `natural_size`, `image_format` not found.

- [ ] **Step 3: Implement** the Interfaces above. A step counts as "above" or "below" a scale only with a margin (for example ×1.001), so float noise never picks the same step. `fit_scale` is `min(1, area.w / picture.w, area.h / picture.h)`, and 1 when any of the four is 0. `image_format` maps by lower-case extension: png, jpg/jpeg, gif, webp, bmp, ico, tif/tiff, svg.

- [ ] **Step 4: Run them to see them pass**

Run: the command of Step 2. Expected: 6 passed.

---

### Task 2: The picture element, the zoom buttons and the keys

**Files:**
- Modify: `src/app/picture.rs`, `src/app/mod.rs` (actions, `PICTURE_CONTEXT`, `key_bindings()`, `each_shortcut_reaches_its_action`)
- Modify: `src/browse/mod.rs` (move `CHECKER_SIDE`, `checker_squares` and the test `the_checkerboard_has_every_other_square_cut_to_the_picture` to `picture.rs`)

**Interfaces:**
- Consumes: Task 1's `Zoom`, `fit_scale`, `natural_size`.
- Produces, in `crate::app`: actions `ZoomInPicture`, `ZoomOutPicture`, `FitPicture`; `pub const PICTURE_CONTEXT: &str = "RadPicture";` with bindings in `Some(PICTURE_CONTEXT)`: `cmd-=` and `cmd-+` → `ZoomInPicture`, `cmd--` → `ZoomOutPicture`, `cmd-0` → `FitPicture`. (`Zoom` is already an action name: the window's zoom.)
- Produces, in `crate::app::picture`:
  - `pub enum PictureSource { File(PathBuf), Bytes(Arc<Image>) }`
  - `pub fn picture_size(source: &PictureSource, svg: bool, window: &mut Window, cx: &mut App) -> Option<Size<Pixels>>` — the natural size once GPUI has decoded it (`use_asset::<ImgResourceLoader>` for a file, `Image::use_render_image` for bytes); `None` while it loads or when it fails.
  - `pub fn picture_element(id: impl Into<ElementId>, source: PictureSource, natural: Option<Size<Pixels>>, zoom: Zoom, area: Rc<Cell<Size<Pixels>>>, cx: &App) -> AnyElement` — the picture on the checkerboard, centered. Fit: at most its natural size, shrunk to fit (as `ObjectFit::ScaleDown` against the natural size). A scale: natural size × scale, and the area scrolls in both directions. `area` gets the area's size at each paint. While loading: "Loading…"; when it fails: "This picture cannot be shown.". No focus and no key context: the caller adds `.track_focus(..)` and `.key_context(PICTURE_CONTEXT)` on its own container.
  - `pub fn zoom_buttons(id: &'static str, zoom: Zoom, fit: f32, on_zoom: impl Fn(Zoom, &mut Window, &mut App) + 'static) -> Div` — `−` (Minus), the middle button (`zoom.label()`, a click sends `zoom.toggled()`) and `+` (Plus), all `.xsmall()`; − and + are disabled when `zoom_out`/`zoom_in` give `None`.

- [ ] **Step 1: Write the failing test.** In `each_shortcut_reaches_its_action`, after the font loop:

```rust
// In a picture, ⌘= ⌘+ ⌘- ⌘0 zoom it; elsewhere they still change the code font.
let browse_picture = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT, PICTURE_CONTEXT];
let review_picture = ["Root", WINDOW_CONTEXT, REVIEW_CONTEXT, PICTURE_CONTEXT];
let zoom: [(&'static str, &dyn Action); 4] = [
    ("cmd-=", &ZoomInPicture),
    ("cmd-+", &ZoomInPicture),
    ("cmd--", &ZoomOutPicture),
    ("cmd-0", &FitPicture),
];
for (key, action) in zoom {
    for names in [&browse_picture[..], &review_picture[..]] {
        assert!(does(key, names, action), "{key} in {names:?}");
    }
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --bin rad each_shortcut_reaches_its_action`
Expected: compile errors: `PICTURE_CONTEXT`, `ZoomInPicture`, … not found.

- [ ] **Step 3: Add the actions, the context and the bindings** (Interfaces above).

- [ ] **Step 4: Run it to see it pass**

Run: the command of Step 2. Expected: 1 passed.

- [ ] **Step 5: Implement `PictureSource`, `picture_size`, `picture_element` and `zoom_buttons`**, and move the checkerboard code with its test. No unit test for the element and the buttons: they are only drawing. Browse and Review use them in Tasks 3 and 4.

- [ ] **Step 6: Build and run the moved test**

Run: `cargo test --bin rad the_checkerboard_has_every_other_square` (dead-code warnings for unused items are expected until Task 3)
Expected: 1 passed.

---

### Task 3: Browse zooms its pictures

**Files:**
- Modify: `src/browse/mod.rs` (`Tab`, `BrowseView`, the editor area where `picture_view` is called, `picture_view` itself, `render_bottom_bar`, the root's actions)

**Interfaces:**
- Consumes: Task 2's `picture_element`, `picture_size`, `zoom_buttons`, `PICTURE_CONTEXT`, the three actions; Task 1's `Zoom`, `fit_scale`.
- Produces: nothing for later tasks.

- [ ] **Step 1: Implement.**
  - `Tab` gets `zoom: Zoom` (`Zoom::Fit` for a new tab; not saved in `projects.json`). `BrowseView` gets `picture_area: Rc<Cell<Size<Pixels>>>`.
  - `picture_view` goes: the editor area shows a container with `.track_focus(&focus).key_context(PICTURE_CONTEXT)` (as `picture_view` tracked `focus` before) and `picture_element(.., PictureSource::File(path), natural, tab.zoom, picture_area, cx)`. `picture_info` (the "W × H · size" label) gets its size from `picture_size` (it already halves an SVG's size; keep its label as it is).
  - `render_bottom_bar`: when the active tab shows a picture, `zoom_buttons("picture-zoom", tab.zoom, fit, …)` on the right, before Copy Path, with `layout::bar_divider(cx)` between them. `fit` is `fit_scale(picture_area.get(), natural)`; `on_zoom` sets the active tab's `zoom` and notifies.
  - The root handles `ZoomInPicture`, `ZoomOutPicture` and `FitPicture` only while the active tab shows a picture (`.when(shows_picture, |d| d.on_action(..))`, as `LocateInTree` does). In: `zoom_in(fit)`; Out: `zoom_out(fit)`; Fit: `Zoom::Fit`. A `None` changes nothing.
  - Update the doc comment of `render_bottom_bar` to name the zoom buttons.
- No unit test: this is the wiring and the look. Manual check #195 (Task 5).

- [ ] **Step 2: Build, test and lint**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: all tests pass; no warnings.

---

### Task 4: Review shows the old and the new picture

**Files:**
- Modify: `src/review/git.rs` (a `blob_size` function)
- Modify: `src/review/view.rs` (`Loaded`, `Preview`, `ReviewView` fields, `select`, `load_preview`, `render_preview`, the root's actions, tests)

**Interfaces:**
- Consumes: Tasks 1–2 (`Zoom`, `fit_scale`, `picture_element`, `picture_size`, `zoom_buttons`, `PictureSource::Bytes`, `PICTURE_CONTEXT`, the three actions), `document::image_format`, `document::is_image`, `document::is_svg`, `browse_target`, `git::show_blob`, `Category::sides()`.
- Produces, in `src/review/git.rs`: `pub fn blob_size(worktree: &Path, blob: &str) -> Result<u64>` (`git cat-file -s <blob>`).
- Produces, in `src/review/view.rs`:
  - `const PICTURE_LIMIT: u64 = 32 * 1024 * 1024;` and `const PICTURE_TOO_LARGE: &str = "This picture is larger than 32 MB and is not shown.";`
  - `fn picture_targets(worktree: &Path, change: &Change) -> [Option<DocUri>; 2]` — `[browse_target(.., DiffSide::Original), browse_target(.., DiffSide::Modified)]`.
  - `fn read_side(worktree: &Path, uri: &DocUri, limit: u64) -> Result<Vec<u8>, String>` — checks the size first (`fs::metadata` or `git::blob_size`); over `limit` gives `Err(PICTURE_TOO_LARGE.into())`; other errors give their text.
  - `fn picture_label(side: &str, size: Option<(u32, u32)>) -> String` — `"Index · 64 × 64"`, or only the side before the picture is decoded.
  - `fn stale_pictures(old: &[Arc<Image>], new: &[Arc<Image>]) -> Vec<Arc<Image>>` — the old pictures whose `Image::id()` is not in `new`.

- [ ] **Step 1: Write the failing tests** (in `view.rs` tests; the repository helpers are `crate::review::commit::tests::{empty_repo, git_ok}`):

```rust
#[test]
fn a_picture_change_shows_the_sides_that_have_content() {
    // Build `Change`s as `browse_target_maps_each_category_and_side` does, with path
    // "img/logo.png", and assert `picture_targets(Path::new("/w"), &change)`:
    // - Staged, Added, old_blob None, new_blob "new": [None, Some(Git Index "img/logo.png" "new")]
    // - Staged, Deleted, old_blob "old", new_blob None: [Some(Git Head "img/logo.png" "old"), None]
    // - Unstaged, Modified: [Some(Git Index "img/logo.png" "old"), Some(File "/w/img/logo.png")]
    // - Staged, Renamed, orig_path "img/old.png": [Some(Git Head "img/old.png" "old"),
    //   Some(Git Index "img/logo.png" "new")]
}

#[test]
fn a_side_is_read_from_the_working_file_or_from_git() {
    // empty_repo(); write bytes b"\x89PNG-ish" to pic.png; add and commit; blob id from
    // `git rev-parse HEAD:pic.png`. read_side(File) and read_side(Git { blob, .. }) with
    // PICTURE_LIMIT both give Ok(those bytes).
}

#[test]
fn a_side_over_the_limit_is_not_read() {
    // The same repository; read_side(.., 4) gives Err(PICTURE_TOO_LARGE.to_string()) for the
    // File side and for the Git side.
}

#[test]
fn a_side_label_has_the_side_and_the_size() {
    assert_eq!(picture_label("Index", Some((64, 64))), "Index · 64 × 64");
    assert_eq!(picture_label("Working file", None), "Working file");
}

#[test]
fn pictures_no_longer_shown_leave_the_cache() {
    let png = |b: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, b.to_vec()));
    let (a, b, c) = (png(b"a"), png(b"b"), png(b"c"));
    let stale = stale_pictures(&[a.clone(), b.clone()], &[b.clone(), c]);
    assert_eq!(stale.iter().map(|i| i.id()).collect::<Vec<_>>(), vec![a.id()]);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --bin rad -- a_picture_change a_side_ pictures_no_longer`
Expected: compile errors: `picture_targets`, `read_side`, `picture_label`, `stale_pictures`, `PICTURE_LIMIT` not found.

- [ ] **Step 3: Implement `blob_size`, the constants and the four functions.**

- [ ] **Step 4: Run them to see them pass**

Run: the command of Step 2. Expected: 5 passed.

- [ ] **Step 5: Implement the preview.**
  - A picture change: `is_image(change.path) && !is_svg(change.path)` (an SVG keeps its diff). Unmerged rows keep their message.
  - `Loaded::Pictures([Option<Result<Vec<u8>, String>>; 2])`: in `load_preview`'s background task, a picture change reads `picture_targets` with `read_side(.., PICTURE_LIMIT)` instead of the patch.
  - `Preview::Pictures([Option<PictureSide>; 2])` with `struct PictureSide { side: &'static str, picture: Result<Arc<Image>, String> }`; `side` from `Category::sides()`; the image from `Image::from_bytes(image_format(path), bytes)`.
  - When a new `Preview` replaces pictures (a new selection or a reload), `stale_pictures` of the old and the new list each get `remove_asset(cx)`.
  - `ReviewView` gets `picture_zoom: Zoom`, `picture_area: Rc<Cell<Size<Pixels>>>` (the new side's area; the old side's when only it shows) and `picture_focus: FocusHandle`. `select` sets `picture_zoom = Zoom::Fit` when the selection changes; a reload of the same selection keeps it and does not set `Preview::Loading` again.
  - `render_preview`: for `Preview::Pictures`, the sides one after the other, old first: `h_flex` in Split, `v_flex` in Unified, each side `flex_1`, a muted `text_xs` label (`picture_label`) over its `picture_element` (or over its error text). The container has `.track_focus(&picture_focus).key_context(PICTURE_CONTEXT)` and a click focuses it. In the header line, `zoom_buttons("review-picture-zoom", …)` comes before Open in Browse.
  - The root handles the three actions only while `Preview::Pictures` shows, as Browse does.
- No unit test for the drawing. Manual checks #196 and #197 (Task 5).

- [ ] **Step 6: Build, test and lint**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: all tests pass; no warnings.

---

### Task 5: Docs, manual checks and the last run

**Files:**
- Modify: `docs/setup.md`, `docs/manual-checks.md`, `docs/progress.md`

- [ ] **Step 1: `docs/setup.md`.** After the Markdown Preview bullet (it starts "In Browse, a Markdown file"), a bullet on pictures in Browse: which files show as a picture, the checkerboard, Fit, −, the middle button, +, the steps, scrolling, ⌘= ⌘+ ⌘− ⌘0 while the picture has the focus, and a zoom per tab. After the "Diff header" paragraph, a "**Pictures.**" paragraph on Review: the old and the new picture, the labels, Split and Unified, one zoom, Fit for a new change, the 32 MB limit and its text, the text for a picture that does not decode, and that an SVG keeps its diff.

- [ ] **Step 2: `docs/manual-checks.md`.** A section "Pictures in Review and zoom (added 2026-12-07)" before "End-to-end walkthrough (M6)", with:
  - #195 Browse: a large PNG, a small PNG and an SVG: Fit, + and − through the steps, the ends grey, the middle button, scrolling, ⌘= ⌘+ ⌘− ⌘0 after a click on the picture, and ⌘= in a text file still changes the font; two picture tabs keep their own zoom.
  - #196 Review sides and layout: a changed, an added, a deleted and a renamed PNG under Unstaged, Staged and a commit in the Tree; the labels; Split and Unified; another change while one loads; the zoom back at Fit.
  - #197 Review zoom and errors: + and − change both pictures; keys after a click on them; ⌘R keeps the zoom; a broken PNG and a PNG over 32 MB in a scratch repository; an SVG keeps its diff.

- [ ] **Step 3: `docs/progress.md`.** A section "Pictures in Review and zoom (2026-12-07)" before "## Next": what the owner asked, what was built, the tests by name, and the manual checks #195–#197 not run yet.

- [ ] **Step 4: The last run**

Run: `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`
Expected: no output from fmt, no warnings, all tests pass. Then ask the owner whether to commit.

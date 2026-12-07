# Pictures in Review and zoom for pictures (design)

Approved by the owner on 2026-12-07. A small change: this is the short design.

## Intent

- For a changed picture, Review shows only "Binary file changed" (the kit's text for a binary file). The owner wants to see the picture, as Browse shows it. They want the old and the new picture if that is not much more work. It is not: Review already finds each side of a change, as a file on disk or a Git blob (`browse_target`), and it can read a blob (`git::show_blob`). The new side alone needs that too, for staged changes and commits.
- The owner wants − and + to zoom a picture, in Browse and in Review.

## Behavior (the owner's)

- Review shows a changed picture file as pictures, not as a diff: the old one and the new one.
- − and + zoom the picture, in Browse and in Review.
- The zoom buttons are in the bars that RAD already has: in Browse, the bar under the editor; in Review, the line above the diff.

## Calls I made (approved with the design)

- **Which files.** The formats that Browse shows from disk as a picture: `document::is_image` and not `document::is_svg`. An SVG keeps its text diff in Review.
- **Sides.** Each side comes from `browse_target`: a file on disk, or a Git blob. Review reads both kinds as bytes and draws them with `gpui::Image::from_bytes`. A side without content is left out: an added or untracked file shows only the new picture, and a deleted file only the old one.
- **Labels.** Over each picture: the name of its side from `Category::sides()` (for example "index" or "worktree") and its size in pixels, for example "64 × 64".
- **Layout.** Split shows the old picture on the left and the new one on the right. Unified shows the old picture on top. The Split/Unified button stays.
- **Fit.** Fit is the default, as Browse shows a picture today: a picture shrinks to fit its area and never grows, and it stays centered.
- **Zoom steps.** 10, 25, 50, 75, 100, 150, 200, 300, 400, 600, 800, 1200 and 1600%. From Fit, + goes to the first step above the scale that Fit uses, and − to the first step below it. − stops at 10% and + at 1600%; at an end, its button is grey.
- **Middle button.** Between − and +, a button shows "Fit" or the zoom, for example "150%". A click goes from a zoom to Fit, and from Fit to 100%.
- **100%.** One pixel of the picture is one point of the screen, as Actual Size in macOS Preview.
- **Scrolling.** A picture larger than its area scrolls, in both directions. A smaller one stays centered.
- **One zoom in Review.** Both pictures use the same zoom, so they compare. Fit fits each picture into its own area. + and − from Fit start from the new picture's Fit scale (the old one's when only it shows).
- **Keys.** While the picture has the keyboard focus (a click on it gives it), ⌘= and ⌘+ zoom in, ⌘− zooms out, and ⌘0 goes back to Fit. There they take the place of the code font's keys, as the terminal takes them for its own font.
- **How long a zoom stays.** In Browse, a picture tab keeps its zoom while it is open; `projects.json` does not save it, and a new tab starts at Fit. In Review, the zoom goes back to Fit when another change shows. A refresh of the same change keeps the zoom.
- **Places.** In Browse's bar, the zoom buttons are on the right, before Copy Path, with a thin line (`layout::bar_divider`) between them. In Review's line, they come before Open in Browse.
- **Limits and errors.** Review does not read a side larger than 32 MB; that side shows "This picture is larger than 32 MB and is not shown." A side that does not decode shows "This picture cannot be shown.", the text Browse shows. A Git LFS pointer in Git is such a side.
- **Loading.** Review reads the sides on a background thread, as it reads a patch, and shows "Loading…" until it has them. When another change shows, Review removes the last change's pictures from GPUI's cache, as Browse does for a changed file.

## Approaches

1. **Zoom buttons in the bars that RAD has** (chosen): Browse's bar under the editor and Review's line above the diff. This matches where RAD puts its other buttons, and nothing covers the picture. The buttons are in two places in the code.
2. **Floating zoom buttons** in the picture's bottom right corner, the same in both views: one piece of code, but the buttons cover part of the picture, and RAD has no floating buttons.
3. **Only the new picture in Review:** a little less work, but no comparison of old and new. The owner prefers both.

## Non-goals

- No picture for a Git snapshot that Browse opens (Open in Browse on the HEAD or index side of a picture still shows "Binary file").
- No pinch zoom, no zoom with ⌘ and the scroll wheel, no zoom around the pointer.
- No swipe or onion-skin comparison, as GitHub has.
- No menu items for zoom.

## Limits that stay

- GPUI smooths a zoomed picture: at a large zoom, a small picture looks soft, not like square pixels.
- GPUI draws an SVG from a picture at twice its size, so above 200% an SVG in Browse looks soft.

## Left to the builder

- Where the shared picture code lives (one module that both views use) and its names.
- How − and + know the scale that Fit uses (for example, kept from the last paint).

## What the tests pin

- The zoom steps: from Fit at 37% (+ gives 50%, − gives 25%) and at 100% (+ gives 150%, − gives 75%), from a step, and the ends at 10% and 1600%.
- Which sides show for an added, a deleted, a changed and a renamed picture.
- The label "64 × 64".
- The keys: in a picture ⌘=, ⌘+, ⌘− and ⌘0 reach the zoom; elsewhere they still change the code font (`each_shortcut_reaches_its_action`).
- The look gets manual checks.

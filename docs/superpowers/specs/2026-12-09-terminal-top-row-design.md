# Terminal top row — design

Date: 2026-12-09. Size: a small change.

## Intent

The owner wants every view to look the same. Browse and Review have a top row of buttons under the title bar. Terminal has none: its first row is the tab bar of the sessions. Terminal gets the same top row, with Rename, Split Right and Split Down.

## Goals

- Terminal's top row comes from `ui::top_row` in `src/app/ui.rs`, as Browse's and Review's do. It has the same height, padding and button style.
- Rename is at the left end. Split Right and Split Down are at the right end, where Browse and Review keep their panel buttons.
- Rename moves off the line above each terminal. This is the owner's choice (2026-12-09): one Rename button, not two.

## Non-goals

- No change to the tab bar: its tabs, the double-click and right-click Rename on a tab, and +.
- No new actions, menu items or shortcuts.
- No change to Browse or Review.
- The site's text and screenshots: they show the released app, so they change at the next "update website" after a release.

## Anti-goals

- Two Rename buttons for one session.
- A top row that looks different from Browse's and Review's.

## Constraints

- The shared parts come only from `src/app/ui.rs`: `top_row` and `line_button`.
- The buttons run the same code as the existing actions: Rename dispatches `RenameSession`, and Split Right and Split Down call the `split` method that the `SplitRight` and `SplitDown` actions call. So the buttons, the Terminal menu and the shortcuts do the same thing.

## Approaches

1. **The top row in `TerminalPanel::render` (picked).** The panel knows the shown tab and its splits. Browse and Review build their own top rows in the same way.
2. One top row that the window draws for all views. Each view would give the window its buttons and their state. This is a large change to Browse and Review, and the owner sees no difference.
3. The three buttons at the right end of the tab bar. There is no new row, so the terminal keeps its height. But the layout is not the same as Browse's and Review's, which is what the owner asked for.

## Decided

- The order from the top: the top row, the tab bar, the error line (when there is one), then the terminal or its two halves. The terminal gets 29 px less height.
- The top row: `[✎ Rename] … [▥ Split Right] [▤ Split Down]`. The icons are Pencil, Columns2 and Rows2; all three are in RAD already.
- The tooltips: Rename keeps "Or double-click the session's tab". Split Right: "Split Right (⌘D)". Split Down: "Split Down (⇧⌘D)".
- Rename renames the half that has the focus, as a double-click on the tab does.
- Split Right and Split Down are grey (disabled) on a tab that is split and on the New Session tab. These are the cases where ⌘D and ⇧⌘D do nothing (`split_target`). Rename is grey on the New Session tab.
- The line above a terminal keeps the command's icon, the session's name and its folder. An ended session keeps Start Again at the right end of that line, because it belongs to that half.
- When no project is open, there is no top row, as in Browse.

## Left to the builder

- The element ids, and the code that finds the shown session and the half that has the focus, with a unit test for it.
- The comment on `ui::top_row`, `docs/setup.md` (the Terminal view and its split), `docs/support-matrix.md` (Rename), `docs/progress.md`, and a new manual check in `docs/manual-checks.md`.

# Browse: preview tabs and Open with Default App (design)

Approved by the owner on 2026-12-07. A small change: this is the short design.

## Intent

- Today every click on a file in Browse's tree opens a tab that stays, so tabs pile up while the owner looks around. With a preview tab, as in VS Code, looking at files uses one tab, and only the files the owner wants to keep get their own tab. (The why is my reading; the owner gave the behavior.)
- A binary file shows only "Binary file (N bytes) — not shown as text." The owner wants a button there that opens the file in its default app.

## Behavior (the owner's)

- A single click on a file in the tree opens it in the preview tab. The tab's name is in italic.
- The next single click on another file reuses the same tab: no new tab opens.
- A double click on a file opens it as a kept tab: it stays, and its name is not in italic.
- Editing the file keeps the tab.
- At most one preview tab exists.
- Binary files get a second line with a button "Open with Default App", the wording of the tree's right-click menu item.

## Calls I made (approved with the design)

- A single click on a file that already has a tab (kept or preview) only shows that tab.
- With no preview tab, a single click adds one at the end of the tabs. A reused preview tab keeps its place.
- "Editing" means ⌘E: RAD opens files read-only, and an edit starts with ⌘E.
- A double click on the italic tab in the tab bar also keeps it.
- Go to File, Find in Project, Go to Definition, Find References and Back/Forward open kept tabs, as today.
- One preview tab per project. After a restart it is still the preview tab: `projects.json` saves a `preview` flag with the tab (left out when false; an old file reads as no preview tab).
- The button also shows for files that are too large to show ("File is too large to show …"). It shows only for files on disk, not for Git versions of a file.

## Approaches

1. **A flag on each tab** (chosen): `Tab` gets `preview: bool`. The tree's single click puts a file into the tab with the flag, or makes one; a double click, ⌘E or a double click on the tab clears it. A flag cannot point at the wrong tab after a tab closes.
2. **An index of the preview tab** in `ProjectBrowse` (like `active`): every close and every new tab must correct it. More places to get wrong for the same result.
3. **A preview area outside the tabs** (a panel that shows the clicked file): new UI that the owner did not ask for.

## Non-goals

- No setting to turn preview tabs off.
- No preview tabs for the other ways to open a file.
- No keyboard way to keep a tab (the tree has no keyboard navigation).

## Left to the builder

- Names in code. "Preview" already names the formatted Markdown view (`Tab::source`, `document::has_preview`), so the new flag's comments must say "preview tab".
- Tests: the place of a file (its own tab, the preview tab, or a new tab) as a pure function; the saved flag in `SavedDocument` (written only when true, missing reads as false); which content shows the button.

# Side icons in brackets on snapshot tabs — design

Approved by the owner on 2026-12-10 ("Yes, build it"), after a preview of the icons.

## Intent

Open in Browse from Review opens read-only snapshots. Their tabs show a word after the file name: (HEAD), (Index), (base) and (parent). The tab of a file of a commit from the Tree already shows the commit icon in place of (commit) (manual check #243). The owner asked for icons for the other words too, in square brackets, with the full name of the side in the tab's tooltip.

## What changes

- A snapshot tab shows the file name, then the icon of its side in brackets: `alpha.md [icon]`. The brackets and the icon have the color of the name: lighter when the tab is not active.
- The icons are Lucide icons from the kit:

| Side | Icon | Why |
| --- | --- | --- |
| HEAD | map-pin | "you are here": the last commit |
| Index | package | the files packed for the next commit |
| base | git-fork | where the branch split off |
| parent | undo-dot | one step back from the commit |
| commit | git-commit-horizontal | as now |

- The tooltip puts the full name of the side in brackets: `docs/alpha.md [parent commit] in ~/prj/x`. The full names are "commit", "parent commit", "HEAD, the last commit", "Index, the staged file" and "base, where the branch started".

## Approaches

1. Icons in brackets after the name, with the full name in the tooltip. The owner picked this.
2. Icons without brackets, as the commit icon was. The owner asked for brackets.
3. Keep the words. The owner asked for icons.

## Non-goals

- The line above the editor keeps its text, such as "read-only parent commit snapshot …".
- Notes that name a file (`DocUri::file_name`) keep the word.
- File tabs and library-source tabs do not change.

## Calls made for the owner

- The commit tab gets brackets too, so all snapshot tabs look the same.
- Icons that RAD already shows for other things are not used: git-branch, git-graph, rotate-ccw-clock, crosshair and locate-fixed.
- The brackets do not turn italic or bold with the name.

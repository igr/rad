# Shared UI components: design

Date: 2026-12-08. Approved by the owner in chat ("Bars and list rows").

## Why

The owner wants every view to draw its bars, titles, buttons and list rows the same way, from one place in the code. The line above a terminal was higher than the line above Browse's editor. The bottom bars, the top rows, the panel titles and the list rows had the same kind of drift.

## Decision

One module, `src/app/ui.rs`, holds every shared size and one function per part. The views call these functions. They do not set the height, padding, text size or colors of these parts themselves. `src/app/layout.rs` keeps only the math that fits panel widths in a narrow window.

## Approaches

- One module with the sizes and a function per part (chosen). There is one place to change. The bottom bar and the header line already work this way.
- Shared constants only. Each view still writes its own chain of styles, so the views drift again.
- A UI settings file read at run time. More code, and the owner asked for one configuration in the code.

## Parts

| Part | Function | Size | Used by |
| --- | --- | --- | --- |
| Top row | `top_row` | 29 px with its bottom border | Browse, Review |
| Tab bar and tab | `tab_bar`, `tab`, `tab_label` | 29 px bar, 28 px tab | Browse's files, Terminal's sessions |
| Header line | `header_line` | 25 px | Browse's editor, Review's diff, Review's Tree, each terminal |
| Bottom bar | `bottom_bar`, `bar_divider` | 33 px, `px_1` | the Projects bar, Browse, Review |
| Panel title | `panel_title` | 28 px, extra small semibold grey text, upper case | PROJECTS, OUTLINE, FIND IN PROJECT, REFERENCES |
| Side panel | `side_panel` | the theme's panel color | Browse's files and outline, Review's list and Tree |
| Buttons | `bar_button` (small, ghost), `line_button` (extra small, ghost), `toggle_button` (a line button, primary while on), `close_button` (a line button with ×) | | bottom bars; top rows, header lines, titles, tabs, rows |
| List row | `list_row`; `list_line` for a heading or a note | 24 px, one line | file tree, outline, Review's list, Go to File, past sessions, References, the Projects bar's groups and list |
| Two-line row | `two_line_row` | 44 px | the Projects bar's open projects, Find in Project's results |
| Row colors | `config::row_colors`, `config::projects_row_colors`, `selectable` | hover and selection from the theme | every list and Review's Tree; the Projects bar keeps its own colors, because it has its own background |
| Indent | `INDENT`, `indent` | 14 px a level | file tree, outline, Review's list |

## What the owner sees change

- Browse's bottom bar gets the padding of the other bottom bars. Its picture zoom buttons move to the header line, as in Review.
- Details…, Open in Browse and Retry become ghost buttons, like the other bar buttons.
- All panel titles have one height, one weight and upper case.
- Rows of the file tree and the outline grow from 22 to 24 px. Rows of the Projects bar's groups and list shrink from 26 to 24 px. Find in Project's results grow from 36 to 44 px.
- Review's list, Review's Tree, Go to File, past sessions, the outline and the results use the file tree's hover and selection colors. List rows do not show a pointing hand, as in the file tree.

## Not in scope

- The window's title bar: it is the kit's `TitleBar`.
- Dialogs. Review writes its own confirm dialog and footers; using the shared ones is a later step.

## Checks

No unit test can see what a view draws. The color rule keeps its test in `config.rs`. Manual check #227 measures the parts in window captures of a RAD Test copy.

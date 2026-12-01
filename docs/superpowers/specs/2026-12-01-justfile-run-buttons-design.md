# Run buttons for justfile recipes (design, 2026-12-01)

## Intent

The owner runs `just` recipes often. In Browse, a justfile should show a ▶ before each recipe, as Zed does, so one click runs the recipe.

## Approaches

- **RAD's own scanner** (chosen by the owner): RAD finds the recipe lines with a small line scanner and draws the ▶ itself. No new dependency. A rare odd line can get a ▶; a click then makes just report that there is no such recipe.
- Copy the tree-sitter-just grammar into RAD: exact positions, but a large generated C file, a build step and updates by hand. The published crate (0.2.0) needs tree-sitter 0.25, which Cargo cannot link next to RAD's 0.26.
- A list of recipes (in the outline or as a Terminal folder) instead of the gutter: simpler, but not the gutter that the owner asked for.

The UI kit's gutter draws only colored bars, with no icons or clicks, and the kit cannot take a new language for colors. Justfiles stay plain text.

## Design

- Files: named `justfile` in any letter case, or `.justfile` (the names just looks for). Not `*.just` files: they are modules or imports that run through the main justfile (`just module::recipe`). (Builder's call.)
- Recipe lines: a line that starts at column 0 with `name` or `@name` (a letter or `_`, then letters, digits, `_` or `-`), where the first `:` outside quotes (`'`, `"`, `` ` ``) and brackets ends the header and is not part of `:=`. So these are skipped: assignments (`x := …`, also `x:=y`), `alias`, `set`, `export`, `unexport`, `import`, `mod`, comments, attribute lines (`[private]`), indented lines (recipe bodies) and the lines inside a multi-line string (`'''`, `"""`, ```` ``` ````).
- Each recipe line gets a ▶ in a strip before the line numbers (about 14 px wide, at the editor's left edge, only in justfiles). The buttons follow scrolling. Tooltip: "Run just <recipe>".
- A click starts a new Terminal session named "just <recipe>" that runs `just --justfile <path> <recipe>`, shows the Terminal view and focuses the session. The path is relative to the project folder when the file is inside it. just runs the recipe in the justfile's folder. A recipe that needs arguments runs anyway, and just prints its usage (the owner's choice). When the recipe ends, the session goes on in a login shell, as for other commands.
- A justfile whose path contains `'` or `\` gets no ▶: RAD could not quote that path safely for every shell (fish reads `\` inside single quotes). (Builder's call.)
- When Browse reloads a changed file, RAD scans it again.

## Tests

`browse/justfile.rs` (new): which file names are justfiles; recipe lines with parameters, defaults that hold `:` in quotes or brackets, dependencies, `@`, `_private` names and after attribute lines; the skipped lines (assignments with and without spaces, `alias`, `set`, `export`, `import`, `mod`, comments, bodies, multi-line strings); the command and the path rule. The ▶ strip, scrolling and the click: manual check.

"""Writes THIRD_PARTY_NOTICES.md from `cargo tree` (the crates that the rad binary is built from)."""
import subprocess
# Not from `cargo metadata`: it also lists the crates that only the tests need.
tree = subprocess.run(["cargo", "tree", "--locked", "--edges", "normal,build", "--target", "all", "--prefix", "none", "--format", "{p}\t{l}\t{r}"], capture_output=True, check=True, text=True).stdout
rows = set()
for line in tree.splitlines()[1:]:  # The first line is RAD.
    crate, license, repository = line.removesuffix(" (*)").split("\t")
    name, version = crate.split()[:2]
    rows.add((name, version.removeprefix("v"), license or "see crate", repository))
rows = sorted(rows)
by_license = {}
for r in rows:
    by_license[r[2]] = by_license.get(r[2], 0) + 1
out = ["# Third-party notices", "",
       "RAD is built from the components below. Each keeps its own license; full texts are in each crate's source (`~/.cargo/registry/src`) and upstream repository. The crate list is a superset: it also includes dependencies that are only compiled for other platforms. Where a crate offers a choice of licenses, RAD uses it under the permissive option (MIT or Apache-2.0). MPL-2.0 crates are used unmodified.", "",
       "## Bundled components that are not separate crates", "",
       "| Component | Version | License | Where |", "| --- | --- | --- | --- |",
       "| Ghostty terminal core and renderer | 1.4.0 (commit 83fb956) | MIT | statically linked through `gpui-libghostty` |",
       "| Lucide icons | 1.43.0 | ISC | embedded SVGs through `gpui-kit-assets` |",
       "| Material Icon Theme (file icons) | 5.40.0 | MIT, Copyright (c) 2025 Material Extensions | 86 SVG files in `assets/icons` (file icons, the folder icon, and the Claude, OpenCode and Antigravity icons; Antigravity's is the theme's `gemini-ai.svg`), embedded; license text in `assets/icons/LICENSE-material-icon-theme` |",
       "| Lobe Icons (Codex icon) | 1.107.0 | MIT, Copyright (c) 2023 LobeHub | `assets/icons/codex.svg`, embedded; license text in `assets/icons/LICENSE-lobe-icons` |",
       "| Tree-sitter grammars | see crates below | MIT | statically linked |", "",
       "Build-only tools (not shipped): Zig 0.17.0 (MIT), Rust 1.100.1. External programs RAD runs but does not ship: Git, the user's shell, JDT LS (EPL-2.0), Kotlin LSP (Apache-2.0).", "",
       "## License summary", "", "| License expression | Crates |", "| --- | --- |"]
out += [f"| {k} | {v} |" for k, v in sorted(by_license.items(), key=lambda kv: -kv[1])]
out += ["", f"## Crates ({len(rows)})", "", "| Crate | Version | License | Repository |", "| --- | --- | --- | --- |"]
out += [f"| {n} | {v} | {l} | {r} |" for n, v, l, r in rows]
open("THIRD_PARTY_NOTICES.md", "w").write("\n".join(out) + "\n")
print(len(rows), "crates;", sorted(by_license.items(), key=lambda kv: -kv[1])[:8])

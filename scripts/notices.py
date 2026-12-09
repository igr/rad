"""Writes THIRD_PARTY_NOTICES.md from `cargo metadata` (runtime dependencies of the rad binary)."""
import json, subprocess, sys
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"], capture_output=True, check=True, text=True).stdout)
pkgs = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = meta["resolve"]["root"]
seen, stack = set(), [root]
while stack:
    pid = stack.pop()
    if pid in seen:
        continue
    seen.add(pid)
    for dep in nodes[pid]["deps"]:
        kinds = {k["kind"] for k in dep["dep_kinds"]}
        if kinds & {None, "build"}:
            stack.append(dep["pkg"])
seen.discard(root)
rows = sorted((pkgs[i]["name"], pkgs[i]["version"], pkgs[i].get("license") or "see crate", pkgs[i].get("repository") or "") for i in seen)
by_license = {}
for r in rows:
    by_license[r[2]] = by_license.get(r[2], 0) + 1
out = ["# Third-party notices", "",
       "RAD is built from the components below. Each keeps its own license; full texts are in each crate's source (`~/.cargo/registry/src`) and upstream repository. The crate list is a superset: it also includes dependencies that are only compiled for other platforms. Where a crate offers a choice of licenses, RAD uses it under the permissive option (MIT or Apache-2.0). MPL-2.0 crates are used unmodified.", "",
       "## Bundled components that are not separate crates", "",
       "| Component | Version | License | Where |", "| --- | --- | --- | --- |",
       "| Ghostty terminal core and renderer | 1.4.0 (commit 83fb956) | MIT | statically linked through `gpui-libghostty` |",
       "| Lucide icons | 1.43.0 | ISC | embedded SVGs through `gpui-kit-assets` |",
       "| Codex app icon | from ChatGPT.app (2026) | OpenAI's app artwork, no license for reuse: for local use only, not for publishing | `assets/icons/codex.png`, `codex_light.png` (64 px copies), embedded |",
       "| Material Icon Theme (file icons) | 5.40.0 | MIT, Copyright (c) 2025 Material Extensions | 86 SVG files in `assets/icons` (file icons, the folder icon, and the Claude, OpenCode and Antigravity icons; Antigravity's is the theme's `gemini-ai.svg`), embedded; license text in `assets/icons/LICENSE-material-icon-theme` |",
       "| Tree-sitter grammars | see crates below | MIT | statically linked |", "",
       "Build-only tools (not shipped): Zig 0.17.0 (MIT), Rust 1.98.1. External programs RAD runs but does not ship: Git, the user's shell, JDT LS (EPL-2.0), Kotlin LSP (Apache-2.0).", "",
       "## License summary", "", "| License expression | Crates |", "| --- | --- |"]
out += [f"| {k} | {v} |" for k, v in sorted(by_license.items(), key=lambda kv: -kv[1])]
out += ["", f"## Crates ({len(rows)})", "", "| Crate | Version | License | Repository |", "| --- | --- | --- | --- |"]
out += [f"| {n} | {v} | {l} | {r} |" for n, v, l, r in rows]
open("THIRD_PARTY_NOTICES.md", "w").write("\n".join(out) + "\n")
print(len(rows), "crates;", sorted(by_license.items(), key=lambda kv: -kv[1])[:8])

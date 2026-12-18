# What RAD is

Short texts and facts for telling people about RAD. Checked against RAD 33 on 2026-12-18. Where to post them: [channels.md](channels.md).

## Texts to copy

One line:

```text
Read code, run AI agents, review every change
```

One sentence:

```text
RAD is a native macOS app for coding with AI agents: read the code, run Claude, Codex, OpenCode or Antigravity in real terminals, and review every change before you commit it.
```

A note for X, Bluesky, Mastodon or LinkedIn (under 280 characters):

```text
I made RAD, a native Mac app for coding with AI agents. Read the code, run Claude, Codex, OpenCode or Antigravity in real terminals, and review every change before you commit it. Free and open source.

https://igr.github.io/rad/
```

The longer text:

```markdown
AI agents write a lot of code, and somebody has to read it. RAD (Read, Ask, Decide) is the Mac app I built for this. It has three views for each project:

- **Browse**: the file tree, an editor, and Go to Definition and Find References for Java, Kotlin, TypeScript, JavaScript and Rust.
- **Terminal**: real terminals, built on Ghostty. Start Claude, Codex, OpenCode or Antigravity with one click. They keep running while you read and review.
- **Review**: the uncommitted changes, or the commits of your branch, as unified or side-by-side diffs. Check the files you want, commit them, and push.

I built it for myself, so it has no plugins and few settings. It is written in Rust with GPUI, the UI framework of the Zed editor. It is free and open source (BSD).

Install: `brew install --cask igr/tap/rad`
```

## Facts

| | |
| --- | --- |
| Website | https://igr.github.io/rad/ |
| Code | https://github.com/igr/rad |
| Price | Free, open source (BSD 2-Clause) |
| Install | `brew install --cask igr/tap/rad`, or the zip from GitHub Releases (22 MB) |
| Needs | A Mac with Apple Silicon, macOS 13 or later |
| Safety | Signed and notarized by Apple. No account, no telemetry |
| Built with | Rust, GPUI, Ghostty's terminal |
| Pictures | `site/images/`: the three views, light and dark, 2560 × 1640 |

## Say this before somebody asks

- It runs only on Macs with Apple Silicon. There is no Intel, Linux or Windows version.
- The agents are not part of RAD. You install them and sign in to them yourself.
- Go to Definition and Find References need a language server that you install.
- There is no merge editor. You solve conflicts in the terminal.
- It is tested on macOS 27 only. Older versions should work.
- RAD is built with Claude Code. The tests and the list of manual checks are in the repository.

## Questions that will come

**Why not Zed or VS Code?** They are full editors with extensions. RAD is smaller. It runs the agents' own command line tools, and review has a view of its own.

**Does RAD send my code anywhere?** RAD itself does not. Git talks to your own remote, and each agent talks to its own service.

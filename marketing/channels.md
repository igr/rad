# Where to share RAD

Checked on 2026-12-18. Rules change, so read them on the page before you post. Reddit does not let scripts read its pages, so its rules here come from third-party guides. More texts and facts: [about.md](about.md).

## For every post

- Say that you made RAD, and that you build it with Claude Code.
- Never ask for votes. Hacker News and Product Hunt both forbid it.
- Post in one place at a time, on a day when you can answer comments.

## The order

Start where a mistake costs little. Keep Hacker News and Product Hunt for later: a second try there is hard.

1. GitHub lists
2. r/ClaudeCode, and Claude's own form
3. r/macapps
4. Hacker News
5. Product Hunt and DevHunt
6. Newsletters, and your own accounts (the note in [about.md](about.md))

## GitHub lists

The line to use:

```text
A native macOS app to browse code, run AI coding agents in terminals, and review Git changes.
```

| List | Stars | How |
| --- | --- | --- |
| [awesome-libghostty](https://github.com/Uzaaft/awesome-libghostty) | 1,000 | Pull request: one line under "AI Tools & Agent Orchestration". The commit message needs the Conventional Commits form |
| [awesome-gpui](https://github.com/zed-industries/awesome-gpui) | 2,200 | Pull request: a file `projects/rad.json`, category Apps, tags AI, Developer Tools, Version Control |
| [open-source-mac-os-apps](https://github.com/serhii-londar/open-source-mac-os-apps) | 52,000 | Pull request: an entry in `applications.json` |
| [awesome-mac](https://github.com/jaywcjlove/awesome-mac) | 121,000 | Pull request: one line under "AI Tools", in all four README files |
| [awesome-claude-code](https://github.com/hesreallyhim/awesome-claude-code) | 60,000 | Only [their web form](https://github.com/hesreallyhim/awesome-claude-code/issues/new?template=recommend-resource.yml), and you must write it yourself. A project must be 14 days old, which RAD is |

## r/ClaudeCode

A simple share goes into the weekly showcase thread. A post of its own must explain what you built, how you used Claude Code, and what you learned ([guide](https://rankhog.com/subreddits/claudecode)).

For the thread:

```markdown
I built RAD with Claude Code: a free, open source Mac app for working with Claude Code and other agents. It has three views for each project: read the code, run the agents in real terminals, and review every change before the commit. One click starts Claude or resumes a past session, and the dot on its tab changes color when Claude is finished or needs you.

https://igr.github.io/rad/
```

For a post of its own, you have good material: 33 releases since 2026-12-01, 588 automatic tests, and 276 manual checks in `docs/manual-checks.md`. Only you can write what you learned.

## Claude's own form

Anthropic shows projects built with Claude on its channels. Open [the community page](https://claude.com/community) and choose "Share your project". The form asks for your name, email, location and social handles. When you send it, Anthropic may show RAD in its marketing without asking you again ([terms](https://support.claude.com/en/articles/15485501-submit-your-build-how-it-works-and-what-you-re-agreeing-to)).

## r/macapps

- One app post in 30 days. Posts about updates count too.
- The main feed needs 200 karma, an account that is 60 days old, the Free flair, and their approval steps before you post ([guide](https://rankhog.com/subreddits/macapps)).
- It also needs the four labels below. For "Trust", the GitHub link and your LinkedIn are enough.
- If you cannot meet this, or they have too many apps of this kind, use their monthly thread, The App Pile.

Title:

```text
[OS] RAD: read code, run AI agents and review their changes in one native app
```

Text:

```markdown
Hi, I'm the developer.

**Problem:** Reading code, running AI agents and checking what they changed usually takes three apps. RAD does it in one window.

**Comparison:** Zed is a full editor with extensions, and it also runs on Linux and Windows. RAD is smaller, and review has a view of its own. Fork is a far more complete Git client, with interactive rebase and a conflict resolver. RAD has the code and the agents' terminals in the same window as the diff.

**Pricing:** Free and open source (BSD 2-Clause): https://github.com/igr/rad

**Trust:** https://github.com/igr/rad and (your LinkedIn). Signed and notarized by Apple. No account, no telemetry.
```

## Hacker News (Show HN)

- **Write the title and the text yourself.** Hacker News forbids generated and AI-edited text, so there is no text to copy here. Use the facts in [about.md](about.md).
- New accounts cannot post a Show HN at the moment ([notice](https://news.ycombinator.com/showlim)). Take part in other threads first.
- Start the title with "Show HN" and link to the GitHub repository. Landing pages are not allowed ([rules](https://news.ycombinator.com/showhn.html)).
- They want to read how and why you made it. Two good subjects: why review gets a view of its own, and how a Ghostty terminal runs inside a GPUI window.

## Product Hunt

You need a personal account, and a new account must get access before it can post ([help](https://help.producthunt.com/posting/how-to-post-a-product)). Add at least two pictures. The recommended size is 1270 × 760, so crop the ones in `site/images/`.

Tagline (60 characters at most):

```text
Read code, run AI agents, review every change
```

Description (keep it under 260 characters):

```text
A native Mac app for coding with AI agents. Read the code, run Claude, Codex, OpenCode or Antigravity in real terminals, and review every change before you commit it. Free and open source, with no account and no telemetry.
```

First comment, from you:

```text
Hi, I'm Igor. I built RAD for myself: AI agents write a lot of code, and I want to read it before I commit it.

It has three views for each project. Browse is for reading the code, Terminal is for running the agents, and Review is for checking the changes and committing them. There are no plugins and few settings.

It needs a Mac with Apple Silicon. What would you miss first in Review?
```

## DevHunt

[DevHunt](https://devhunt.org) is like Product Hunt, for developer tools only. Use the same texts. The listing is free, and a place in a launch week costs $19 ([guide](https://aiidelist.com/product-launch-sites/devhunt)).

## Newsletters

- **Console**: write to hello@console.dev. They review 2 or 3 developer tools each week ([what they look for](https://console.dev/selection-criteria)).
- **Changelog News**: use [their form](https://changelog.com/news/submit). Your own work is welcome. You need an account.

```text
I'm the developer of RAD, a native macOS app for coding with AI agents. You read the code, run Claude, Codex, OpenCode or Antigravity in real terminals, and review every change before you commit it. It is free and open source, written in Rust with GPUI and Ghostty's terminal.

https://github.com/igr/rad
```

## Not now

| Place | Why |
| --- | --- |
| r/opensource | Bans projects that are built with AI or made for AI. It also asks for a year of maintenance and about three contributors ([report](https://www.theregister.com/a/5305392)) |
| r/rust | You must confirm that the project has no significant AI-generated content ([one developer's report](https://dev.to/madsendev/i-built-something-good-with-ai-now-some-developer-communities-dont-want-to-see-it-20mo)) |
| Lobsters | By invitation only. New users cannot share their own work for 70 days ([rules](https://lobste.rs/about)) |
| This Week in Rust | Takes no more project news ([notice](https://github.com/rust-lang/this-week-in-rust/issues/8575)) |

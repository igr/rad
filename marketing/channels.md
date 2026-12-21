# Where to share RAD

Checked on 2026-12-18, and Reddit and Product Hunt again on 2026-12-21. Rules change, so read them on the page before you post. Reddit does not let scripts read its pages, so its rules here come from guides that quote them. More texts and facts: [about.md](about.md).

## For every post

- Say that you made RAD, and that you build it with Claude Code.
- Use your own words. Hacker News and Product Hunt forbid comments made by AI, and several subreddits remove AI text.
- Never ask for votes. Hacker News and Product Hunt both forbid it.
- Post in one place at a time, on a day when you can answer comments.

## The order

Start where a mistake costs little. Keep Hacker News and Product Hunt for later: a second try there is hard.

1. GitHub lists
2. Reddit, in the order of the table below, and Claude's own form
3. Hacker News
4. Product Hunt and DevHunt
5. Newsletters, and your own accounts (the note in [about.md](about.md))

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

## Reddit

| Order | Where | Members | What they want |
| --- | --- | --- | --- |
| 1 | r/ClaudeCode | 546,000 | A detailed post (see below) |
| 2 | r/codex | 242,000 | A showcase with real detail about Codex. The Codex tabs in RAD 37 fit well ([guide](https://rankhog.com/subreddits/codex)) |
| 3 | r/SideProject | 920,000 | No written rules. Say what RAD does and ask for feedback on one thing ([guide](https://rankhog.com/subreddits/sideproject)) |
| 4 | r/coolgithubprojects | 145,000 | No written rules. Link the repository, not the website ([guide](https://rankhog.com/subreddits/coolgithubprojects)) |
| 5 | r/macapps | 269,000 | Karma, an older account and their approval (see below) |
| 6 | r/ClaudeAI | 1.3 million | More than 100 karma, and a post that explains how Claude helped ([guide](https://rankhog.com/subreddits/claudeai)). In December their bot still moved such a post to the megathread ([one developer's report](https://github.com/alecldarlow-cell/dailynoodle/issues/242)) |
| 7 | r/opencodeCLI | 66,000 | A post about OpenCode in RAD, not only about RAD ([guide](https://rankhog.com/subreddits/opencodecli)) |

## r/ClaudeCode

A simple share goes into the weekly showcase thread. A post of its own must explain what you built, how you used Claude Code, and what you learned ([guide](https://rankhog.com/subreddits/claudecode)). Do one of the two, because their rules forbid repeated promotion. Choose a flair. A good picture is `site/images/review-dark.png`.

For the thread:

```markdown
I built RAD with Claude Code: a free, open source Mac app for working with Claude Code and other agents. It has three views for each project: read the code, run the agents in real terminals, and review every change before the commit. One click starts Claude or resumes a past session, and the dot on its tab changes color when Claude is finished or needs you.

https://igr.github.io/rad/
```

For a post of its own, these are the facts on 2026-12-21. Only you can say what you learned from them.

- The first commit was on 2026-11-26. There are 37 releases since 2026-12-01, and 632 automatic tests.
- `docs/manual-checks.md` has 289 manual checks. 25 of them found a bug that the tests had missed. In #201, for example, a click beside the tabs took the focus from the terminal.
- On the first day, one of Claude's test keystrokes went to another app. Now Claude tests a copy of RAD, and only when you are away.
- You asked Claude to remove things too: the step to stage, the top row of the Terminal view, and Back and Forward.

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

- You need a personal account with your real name and photo. A new account must wait one week, or subscribe to their newsletter ([access](https://help.producthunt.com/en/articles/481909-how-can-i-get-access-to-post)).
- Launch in January, because their guide says to avoid holidays. You can schedule up to 30 days ahead, and a launch starts at 12:01 AM Pacific Time ([date](https://help.producthunt.com/en/articles/17734355-3-set-your-goals-and-pick-your-launch-date)).
- The limits below come from [their guide to the form](https://help.producthunt.com/en/articles/17834537-4-build-your-product-page).

Tagline (60 characters at most):

```text
Read code, run AI agents, review every change
```

Description (500 characters at most):

```text
AI agents write a lot of code, and somebody has to read it. RAD is a native Mac app for developers who work with them. Browse the code with Go to Definition. Run Claude, Codex, OpenCode or Antigravity in real terminals. The tab shows when Claude or Codex is finished or needs you. Then review every change as a diff, check the files you want, and commit them. Free and open source, with no account and no telemetry. It needs a Mac with Apple Silicon.
```

| Field | Value |
| --- | --- |
| Link | https://igr.github.io/rad/ |
| Extra link, and the open source field | https://github.com/igr/rad |
| Logo | `site/icon.png` |
| Pricing | Free |
| Launch tags (3 at most) | Developer Tools, Artificial Intelligence, Mac |
| Role | I made this |
| Pictures (1 at least, 3 or more are better) | 1270 × 760. The ones in `site/images/` are higher: add a border at the sides, because a crop cuts the title bar. Use the dark ones, in the order Review, Browse, Terminal |

**Write the first comment yourself.** Product Hunt forbids comments made by AI ([rule](https://help.producthunt.com/en/articles/10030102-commenting-guidelines)), so there is no text to copy here. Answer these questions:

- Who are you, in one line?
- What annoyed you when you checked an agent's work before RAD?
- What do Browse, Terminal and Review do? One line each.
- Who is it for?
- What is different? Review has its own view beside the agents' terminals, and there are no plugins and few settings.
- What is missing? There is no Intel version and no merge editor, and you install the agents yourself.
- What feedback do you want? For example, what would people miss first in Review?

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
| r/rust | An app that is only written in Rust is off-topic ([guide](https://rankhog.com/subreddits/rust)). You must also confirm that the project has no significant AI-generated content ([one developer's report](https://dev.to/madsendev/i-built-something-good-with-ai-now-some-developer-communities-dont-want-to-see-it-20mo)) |
| r/commandline | No apps without a command line, and no projects around AI ([guide](https://rankhog.com/subreddits/commandline)) |
| r/MacOS | App posts only on Saturdays (UTC), and only from established repositories. RAD's is new ([guide](https://rankhog.com/subreddits/macos)) |
| r/vibecoding | Developer tools need approval through their community on X first ([guide](https://rankhog.com/subreddits/vibecoding)) |
| r/ChatGPTCoding | Free projects go into a weekly thread. A post of its own needs approval ([guide](https://rankhog.com/subreddits/chatgptcoding)) |
| Lobsters | By invitation only. New users cannot share their own work for 70 days ([rules](https://lobste.rs/about)) |
| This Week in Rust | Takes no more project news ([notice](https://github.com/rust-lang/this-week-in-rust/issues/8575)) |

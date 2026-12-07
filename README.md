---
category: tech
owner: marty
created_at: 2026-12-06
last_verified: 2026-12-06
source_of_truth: how vchudaev Dashboard is built, where it keeps data and how to run it
guard: none
---

# vchudaev Dashboard

Desktop app that manages vchudaev.dev: fact cards, job applications, AI-written resume and site files, git publish. It replaces the SwiftUI app in `../vchudaev_site_manager`, which stays in place as a reference.

- **Bevy** runs the window and draws the animated background.
- **egui** (`bevy_egui`) draws the panels.
- **Rune** scripts in `scripts/` hold the rules you can change without a rebuild.

## Run

```bash
cargo run
```

Build the app bundle (`build/vchudaev Dashboard.app`):

```bash
scripts/build_app.sh
```

Other modes of the same binary:

| Command | What it does |
|---|---|
| `dashboard --mcp` | MCP server over stdio (12 tools) |
| `dashboard --version` | Version and build commit |
| `VSM_SNAPSHOT=<dir> dashboard` | Saves a PNG of each section, then quits |

## Sections

| Section | What it does |
|---|---|
| Overview | Numbers, pipeline, follow-ups that are due, mail proposals, repo state |
| Applications | `vchudaev_journey/Applications.md` as a list with an editor. Edits save by themselves |
| Fact cards | `.md` cards in `vchudaev_journey/facts`. Capture turns free notes into cards with AI |
| Compose | The AI writes one target file from the cards. Diff, fact check, save |
| Publish | Commit and push per repo. Public repos ask before a push |
| Data flow | Animated diagram of the repos and how data moves between them |
| Settings | Paths, AI engine, targets, mail, Busy Bar, MCP, updates, scripts |

## Data

| What | Where |
|---|---|
| Settings | `~/Library/Application Support/vchudaev-dashboard/settings.json` |
| Mail state | `mail_state.json` in the same folder |
| Secrets | macOS Keychain, service `dev.vchudaev.portfolio-site-manager` |

Keychain accounts: `anthropic`, `openai`, `imap-password`, `busybar-token`. The old app used the same service, so its API keys carry over.

## Mail

The app reads the mailbox over IMAP when it starts. It opens the mailbox read-only and changes nothing in it.

1. Open Settings, then Mail.
2. Type the account (login email). Mail for `contact@vchudaev.dev` runs on Google Workspace, host `imap.gmail.com`.
3. Make a Google app password and save it to the Keychain there.
4. Turn on "Check mail".

`scripts/mail_rules.rn` classifies each message (rejected, interview, assessment, offer, applied). A clear match to one row of `Applications.md` is applied at once. The rest waits on the Overview for a click.

## Busy Bar

The app sends a two-line status to the Busy Bar display through its HTTP API (USB, Wi-Fi or Busy Cloud). `scripts/busybar.rn` builds the text. The LED blinks when mail changes an application.

## Updates

The app compares its build commit with the app repo. When the remote has new commits, a banner offers "Update and restart": `git pull --ff-only`, rebuild, restart. This needs a git remote for this repo.

## MCP

Settings, then MCP server, shows the command and can register the server in Claude Code:

```bash
claude mcp add --scope user vchudaev-dashboard -- /path/to/dashboard --mcp
```

Tools: `list_cards`, `get_card`, `upsert_card`, `delete_card`, `list_applications`, `upsert_application`, `list_targets`, `compose`, `write_target`, `repo_status`, `regenerate_resumes`, `publish`.

## Layout

| Path | What |
|---|---|
| `src/model` | Cards, applications, settings, store |
| `src/ai.rs` | Claude API, OpenAI API, `claude -p` |
| `src/mail.rs` | IMAP fetch, matching, proposals |
| `src/busybar.rs` | Busy Bar HTTP client |
| `src/selfupdate.rs` | Update check and install |
| `src/mcp.rs` | MCP server |
| `src/scripting.rs` | Rune runtime |
| `src/ui` | Bevy app and egui sections |
| `scripts/*.rn` | Rune scripts |

PDF and DOCX for resumes come from `resume-gen/generate.mjs` of the old app (path in Settings, General).

## Tests

```bash
cargo test
```

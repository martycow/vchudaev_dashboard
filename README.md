---
category: tech
owner: marty
created_at: 2026-12-06
last_verified: 2026-12-07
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

Install the app in `/Applications` (the script builds it first and then starts it):

```bash
scripts/install.sh
```

`--dmg` also makes a disk image in `build`. `--dest DIR` sets another folder. If `/Applications` is read-only, the script uses `~/Applications`.

Other modes of the same binary:

| Command | What it does |
|---|---|
| `dashboard --mcp` | MCP server over stdio (23 tools) |
| `dashboard --version` | Version and build commit |
| `VSM_SNAPSHOT=<dir> dashboard` | Saves a PNG of each section, then quits |
| `VSM_SNAPSHOT=<dir> VSM_SNAPSHOT_DEPLOY=1 dashboard` | Saves pictures of the deploy animation (demo run) |
| `VSM_ANALYTICS_SAMPLE=1 dashboard` | Opens Analytics with sample numbers |

## Sections

| Section | What it does |
|---|---|
| Overview | Numbers, pipeline, follow-ups that are due, mail proposals, repo state |
| Applications | The job applications as a list with an editor and a change history. Edits save by themselves |
| Fact cards | `.md` cards in `vchudaev_journey/facts`. Capture turns free notes into cards with AI |
| Compose | The AI writes one target file from the cards. Diff, fact check, save |
| Site | Editor for vchudaev.dev: texts, theme, home page blocks, games, tools, projects, pages and menu |
| Publish | Commit and push per repo. Public repos ask before a push. Each publish opens the deploy pipeline |
| Analytics | Visits, page views, top pages, referrers, countries and clicks on vchudaev.dev |
| Data flow | Animated diagram of the repos and how data moves between them |
| Settings | Paths, look and sound, AI engine, targets, mail, Busy Bar, MCP, analytics, updates, scripts |

## Look

The UI uses a 16-bit console style. All of it is original work.

- Fonts: Departure Mono (text), Silkscreen (headings), Pixelify Sans. All three use the SIL Open Font License. The font files and licenses are in `assets/fonts`.
- Icons: 45 bitmaps of 10 x 10 pixels in `src/ui/icons.rs`.
- Backdrop: Bevy paints a low-resolution scene on the CPU 12 times a second (`src/ui/scene.rs`).
- Feedback: sparks on each click, confetti after a publish, a screen shake on an error.
- Sound: square-wave effects that the app makes itself. Settings, General has the switch and the volume.

## Deploy pipeline

A publish opens a window with a 3D scene. The scene shows six stations. A package moves from one station to the next when the real stage is done.

| Stage | Where | How the app knows that it is done |
|---|---|---|
| Commit | This Mac | `git commit` exits with 0 |
| Push | GitHub | `git push origin HEAD` exits with 0 |
| Build | GitHub Actions | `gh run list` shows the run for the pushed commit as completed |
| Deploy branch | `deploy` branch | `git ls-remote origin deploy` returns a new commit |
| Pull | Raspberry Pi | The home page of vchudaev.dev changes (the Pi timer runs every 5 minutes) |
| Live | vchudaev.dev | The page answers with HTTP 200 |

Only `vchudaev_site` and `vchudaev_resume` deploy the site. For the other repos the stages after Push are skipped.
Bevy renders the scene into a 480 x 270 texture, and the window shows this texture.
The button "Preview the deploy animation" on the Publish screen starts a demo run. The demo run does not commit or push.

## Analytics

The site has no tracker and sets no cookies. Cloudflare serves the site and counts each request. The app reads these counts from the Cloudflare GraphQL Analytics API (dataset `httpRequestsAdaptiveGroups`).

1. Create an API token in the Cloudflare dashboard: My Profile, API Tokens, Create Token, Create Custom Token.
2. Give the token two permissions for the zone `vchudaev.dev`: Zone / Zone / Read and Zone / Analytics / Read.
3. Paste the token in Settings, Analytics. The app keeps the token in the macOS Keychain.

Cloudflare keeps the data for approximately one month. The app saves the daily totals in the database in the data folder, so the history grows on this Mac.
A page view is an HTML answer with status 200. Bots that Cloudflare does not block are in the counts.

Clicks: `public/t.js` in `vchudaev_site` sends `navigator.sendBeacon` to `/e/c/<label>` when a visitor clicks a link or a picture. nginx answers 204. Cloudflare counts the request, and the app shows it as a click. The script obeys Do Not Track.

## Data

| What | Where |
|---|---|
| Settings | `~/Library/Application Support/vchudaev-dashboard/settings.json` |
| Database | `dashboard.db` (SQLite) in the same folder: applications, their history, mail state, daily site counters |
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

When the app runs from `/Applications`, an update builds the new version in the repo and then replaces the installed copy.

The app compares its build commit with the app repo. When the remote has new commits, a banner offers "Update and restart": `git pull --ff-only`, rebuild, restart. This needs a git remote for this repo.

## MCP

Settings, then MCP server, shows the command and can register the server in Claude Code:

```bash
claude mcp add --scope user vchudaev-dashboard -- /path/to/dashboard --mcp
```

Card and publish tools: `list_cards`, `get_card`, `upsert_card`, `delete_card`, `list_applications`, `upsert_application`, `list_targets`, `compose`, `write_target`, `repo_status`, `regenerate_resumes`, `publish`.

Site tools: `site_schema`, `site_get`, `site_set`, `site_insert`, `site_remove`, `site_move`, `site_list_images`, `site_get_page`, `site_set_page`, `site_delete_page`, `site_check`.

## Site editor

The Site section and the site tools change two things in the `vchudaev_site` repo:

- `src/content.toml`: texts, theme, home page blocks, games, tools, projects, pages and menu.
- `src/content/pages/<slug>.md`: the text of each extra page.

The editor keeps the comments in `content.toml`. It writes only the values that you change.

| Button | What it does |
|---|---|
| Save | Writes the file |
| Revert | Drops the changes that are not saved |
| Reload from disk | Reads the file again |
| Check | Looks for missing images, pages without a file and wrong values |
| Test build | Runs `npm run build` in the site repo |

The editor does not commit and does not push. Use Publish for that.

An MCP client reads `site_schema` first. Then it reads values with `site_get` and writes with `site_set`. A path looks like `hero.title`, `games[0].title` or `games[id=pantheon].gallery[2].caption`.

## Layout

| Path | What |
|---|---|
| `src/model` | Cards, applications, settings, store |
| `src/ai.rs` | Claude API, OpenAI API, `claude -p` |
| `src/mail.rs` | IMAP fetch, matching, proposals |
| `src/busybar.rs` | Busy Bar HTTP client |
| `src/selfupdate.rs` | Update check and install |
| `src/deploy.rs` | Follows a publish from the commit to the live site |
| `src/analytics.rs` | Cloudflare analytics client and local history |
| `src/mcp.rs` | MCP server |
| `src/site.rs` | Reads and writes the site content file and pages |
| `src/scripting.rs` | Rune runtime |
| `src/ui` | Bevy app and egui sections |
| `src/ui/theme.rs`, `icons.rs`, `juice.rs` | Pixel style, icons, particles |
| `src/ui/scene.rs` | Backdrop, sound |
| `src/ui/site_editor.rs` | Site section |
| `src/ui/warehouse.rs` | 3D deploy scene |
| `scripts/*.rn` | Rune scripts |
| `Tools/resume-gen` | Standalone tool: resume Markdown to PDF and DOCX |

PDF and DOCX for resumes come from `Tools/resume-gen`, a separate command-line tool in this repo (see `Tools/resume-gen/README.md`). The app bundle carries a copy of it.

## Tests

```bash
cargo test
```

## Database

The app keeps its tables in one SQLite file, `dashboard.db`, in the data folder. The file is private and is not in any repo.

- Fact cards stay Markdown files in `vchudaev_journey`. They are text for people, AI and git.
- Applications are rows in the database. Each save also writes `vchudaev_journey/Applications.md`, so git has a readable copy and a diff.
- If you edit `Applications.md` by hand, the app reads the file on the next load and the file wins. The change shows in the history with the source `file`.
- A missing file or a file without the table does not empty the database.
- On the first start the app moves `Applications.md`, `mail_state.json` and `analytics.json` into the database. The old JSON files stay where they are.

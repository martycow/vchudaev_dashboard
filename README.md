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

- **Bevy** runs the window. One WGSL shader draws the liquid glass: the moving backdrop and the glass panes.
- **egui** (`bevy_egui`) draws the text and the controls on top of the glass.
- **Rune**: `scripts/glass.rn` is the interface (theme, layout, motion and every screen). The app reloads it when the file changes.

The earlier 16-bit console interface is gone. The glass interface is the only one, and the core modules stay the same.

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
| `dashboard --analytics` | Reads Cloudflare once and prints the days, the hours and the problems |
| `dashboard --version` | Version and build commit |
| `GLASS_SNAPSHOT=<dir> dashboard` | Saves a PNG of each section, then quits (the screen must be unlocked and awake) |
| `GLASS_SECTION=<name>` | Starts on one section, or snapshots only that section |
| `GLASS_SNAPSHOT_OPEN=1` | Snapshots with the editor panels open |
| `GLASS_APPEARANCE=light\|dark` | Forces the appearance |

## Sections

| Section | What it does |
|---|---|
| Overview | Numbers, pipeline, follow-ups that are due, site traffic, repo state |
| Applications | The job applications as a list with an editor |
| Fact cards | `.md` cards in `vchudaev_journey/facts` |
| Compose | The AI writes one target file from the cards |
| Site | Editor for vchudaev.dev: `content.toml`, check and test build |
| Publish | Commit and push per repo. Each push asks first. A push opens the deploy pipeline. Rebuilds resume PDF and DOCX |
| Analytics | Visits, page views and requests on vchudaev.dev: per day for 30 days, and today by the hour |
| Mail | Replies to applications: messages to review, the last check, the history |
| Data flow | The system map: you, the app, the four repositories, GitHub Actions, the Raspberry Pi, Cloudflare. Click a box to open its screen |
| Settings | Seven tabs under the title: Look, AI, Connections (repositories, MCP, Cloudflare), Mail, Busy Bar, Targets, Updates |

## How the interface is built

- **Glass**: `src/glass.rs` and `src/glass.wgsl`. One fullscreen material draws the
  moving backdrop and up to 64 glass panes: rounded-rect SDF, lens refraction at
  the bezel, frost blur, chromatic split, rim light, sheen, shadow, pointer glow.
- **Rune**: `scripts/glass.rn` is the interface. It decides the navigation, the theme
  of each section, where every panel sits, the springs and the scene (soap bubbles
  from a generator, colour clouds that turn with time), and it builds all seven
  screens and Settings: each `screen_*` function gets the app's data and returns a tree of
  panels, rows, fields and buttons. The comment block "Building blocks of a
  screen" in the script lists every node and every action.
- **Rust draws and acts**: `src/feed.rs` hands the data to the script,
  `src/view.rs` draws the tree as glass and text (egui on top of the shader),
  `src/act.rs` carries out the actions that clicks ask for. The values of
  controls (search text, chosen tabs, editor fields) live in one map that the
  script reads as `data.ui`.
- The app reloads the script when the file changes. A file that does not compile
  falls back to the built-in copy; a function that fails at run time shows its
  error in place of the screen. A screen is rebuilt only when its data changes.

## Settings

The gear at the bottom of the sidebar opens Settings: colour palette (thirteen sets and
your own four colours), typeface (SF Pro, Rounded, Compact, New York, Mono), text size
and weight, glass body, window opacity, frost, motion, soap bubbles, crisp text,
appearance, and the AI that Compose uses. The look is kept in `glass.json` in the
app's data folder (`~/Library/Application Support/vchudaev-dashboard`, or
`VSM_DATA_DIR`). The script reads it as `prefs` in `theme()` and `scene()`; add a
colour set in `palettes()` and it shows up in Settings.

With "Window opacity" below full the window is see-through: the shader writes
alpha, and the macOS window server blurs what is behind the window
(`CGSSetWindowBackgroundBlurRadius`, a private call that terminal apps use too).
Glass panes stay more solid than the open background.

Text is the system font (SF) in the weights macOS uses (400, 590, 700), drawn
unhinted at sub-pixel places with a little stem thickening,
as macOS draws it. "Crisp text" snaps letters to pixels instead.

## Keys

- `Cmd+1` … `Cmd+7`: sections
- `Cmd+,`: Settings
- `Cmd+R`: reload data


## Safety

The rules that protect data are in Rust (`src/act.rs`), so a script edit cannot
remove them. A push runs only after `publish.ask` and then `publish.push` for the
same repository: two clicks. A card moves to the Trash only on the second click.
Private fact cards are never written to public targets; that rule lives in the core.

## Deploy pipeline

A push opens a conveyor with six stations. A parcel moves to the next station when the real stage is done.

| Stage | Where | How the app knows that it is done |
|---|---|---|
| Commit | This Mac | `git commit` exits with 0 |
| Push | GitHub | `git push origin HEAD` exits with 0 |
| Build | GitHub Actions | `gh run list` shows the run for the pushed commit as completed |
| Deploy branch | `deploy` branch | `git ls-remote origin deploy` returns a new commit |
| Pull | Raspberry Pi | The home page of vchudaev.dev changes (the Pi timer runs every 5 minutes) |
| Live | vchudaev.dev | The page answers with HTTP 200 |

Only `vchudaev_site` and `vchudaev_resume` deploy the site. For the other repos the stages after Push are skipped.
You can close the window of the pipeline. The run continues, and the button "Pipeline" on the Publish screen opens it again.
The button "Preview pipeline" starts a demo run. The demo run does not commit or push.

## Settings

Every value of `settings.json` is a control on the Settings screen, and a change is saved at once. Secrets (API keys, the mail password, the Busy Bar token, the Cloudflare token) go from their field to the macOS Keychain. The app does not show a saved secret again.

## Analytics

The site has no tracker and sets no cookies. Cloudflare serves the site and counts each request. The app reads these counts from the Cloudflare GraphQL Analytics API (dataset `httpRequestsAdaptiveGroups`).

1. Create an API token in the Cloudflare dashboard: My Profile, API Tokens, Create Token, Create Custom Token.
2. Give the token two permissions for the zone `vchudaev.dev`: Zone / Zone / Read and Zone / Analytics / Read.
3. Paste the token in Settings, Connections, Cloudflare analytics. The app keeps the token in the macOS Keychain.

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

1. Open Settings, then the tab "Mail".
2. Type the account (login email). Mail for `contact@vchudaev.dev` runs on Google Workspace, host `imap.gmail.com`.
3. Make a Google app password and save it to the Keychain there.
4. Turn on "Check mail".

`scripts/mail_rules.rn` classifies each message (rejected, interview, assessment, offer, applied). A clear match to one row of `Applications.md` is applied at once. The rest waits on the Mail screen for a click.

## Busy Bar

The app sends a two-line status to the Busy Bar display through its HTTP API (USB, Wi-Fi or Busy Cloud). `scripts/busybar.rn` builds the text. The LED blinks when mail changes an application.

## Updates

When the app runs from `/Applications`, an update builds the new version in the repo and then replaces the installed copy.

The app compares its build commit with the app repo when it starts. When the remote has new commits, Settings, Updates offers "Update and restart": `git pull --ff-only`, `scripts/build_app.sh`, `scripts/install.sh`, restart. This needs a git remote for this repo.

## MCP

Settings, Connections, Claude (MCP), shows the command, and "Register in Claude Code" registers the binary that runs:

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
| `src/frame.rs`, `app.rs` | The window, its state and the background jobs |
| `src/glass.rs`, `glass.wgsl` | The glass shader |
| `src/script.rs`, `feed.rs` | Runs `glass.rn` and hands it the data |
| `src/view.rs`, `ui.rs`, `icons.rs` | Draw the tree that the script returns |
| `src/act.rs` | Carries out the actions of clicks; the safety rules |
| `scripts/glass.rn` | The interface |
| `scripts/mail_rules.rn`, `busybar.rn` | Rules for mail and the Busy Bar |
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

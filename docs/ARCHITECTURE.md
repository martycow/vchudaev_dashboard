---
category: tech
owner: marty
created_at: 2026-12-07
last_verified: 2026-12-07
source_of_truth: how data moves between the four vchudaev repos, the Dashboard app, GitHub Actions, the Raspberry Pi and Cloudflare
guard: none
---

# Architecture of vchudaev.dev

This document shows where data comes from, where it goes, who updates what, who builds and who deploys.
It was checked against the code of the four repos on 2026-12-07 (dashboard `82ef02d`, site `fef5152`, resume `3be9da1`).

## Summary

1. **Source of truth**: fact cards in the private repo `vchudaev_journey` and the applications table in the local database. The site never reads the private repo.
2. **Only the Dashboard writes** (the window, or Claude through its MCP server). It writes to the local clones. Data goes to GitHub only through Publish: `git commit` and `git push`.
3. **Only GitHub Actions builds**. The workflow `Build site` takes `vchudaev_site` and `vchudaev_resume` and puts static files on the `deploy` branch.
4. **The Raspberry Pi deploys itself**. Every 5 minutes it pulls the `deploy` branch. GitHub never connects to the home network.
5. **nginx serves** the site on `127.0.0.1:8080` through Cloudflare Tunnel. Cloudflare also counts visits and clicks.

## System map

```mermaid
flowchart LR
    mail["Mailbox<br/>Gmail IMAP"]
    ai["AI engine<br/>Claude API, OpenAI, claude -p"]
    marty(["Marty"])
    claude["Claude Code / Desktop<br/>MCP client"]
    bar["Busy Bar"]

    subgraph mac["Mac: ~/Documents/Career"]
        app["vchudaev Dashboard<br/>Rust, Bevy, egui, Rune"]
        data[("App data, not in git<br/>settings.json, dashboard.db, Keychain")]
    end

    subgraph gh["GitHub"]
        journey["vchudaev_journey (private)<br/>facts, Applications.md"]
        resume["vchudaev_resume (public)<br/>Resume md/pdf/docx, README, Showcase"]
        site["vchudaev_site (public)<br/>Astro src, content.toml, deploy/"]
        dash["vchudaev_dashboard (public)<br/>app, scripts, Tools/resume-gen"]
        actions["GitHub Actions<br/>Build site"]
        deploy["branch deploy<br/>static files only"]
    end

    subgraph pi["Home: Raspberry Pi"]
        sh["deploy.sh<br/>systemd timer"]
        nginx["nginx 127.0.0.1:8080"]
    end

    cf["Cloudflare<br/>vchudaev.dev"]
    visitor(["Visitor"])

    mail -- "IMAP, read-only" --> app
    app <-- "cards + need / draft" --> ai
    marty -- "facts, edits, Publish" --> app
    claude <-- "MCP stdio, 12 tools" --> app
    app -- "HTTP: two lines + LED" --> bar
    app <--> data

    app -- "facts, Applications.md" --> journey
    app -- "resumes, README" --> resume
    app -- "content.toml, pages" --> site
    dash -- "self-update: pull + build" --> app

    resume -- "repository_dispatch" --> actions
    site -- "push main, cron 30 min" --> actions
    actions -- "force-push dist" --> deploy
    deploy -- "git fetch every 5 min" --> sh
    sh -- "atomic symlink switch" --> nginx

    visitor -- "HTTPS, beacon /e/c/" --> cf
    cf -- "Tunnel (cloudflared)" --> nginx
    cf -- "Analytics API, read" --> app
```

An arrow shows where the data goes. All writes to the repos go through the local clones and `git push`.

## Repos: who writes and who reads

| Repo | Access | Holds | Who writes | Who reads |
|---|---|---|---|---|
| `vchudaev_journey` | private | `facts/*.md`, `Applications.md`, `PROFILE.md` | Dashboard: Cards, Capture, Applications, Mail check, MCP | Dashboard, AI engine (card text in the prompt) |
| `vchudaev_resume` | public | `Resume_*.md/pdf/docx`, `README.md`, `Showcase/`, workflow `notify-site.yml` | Dashboard: Compose, resume-gen. Marty adds Showcase files | Astro build in Actions, recruiters on GitHub |
| `vchudaev_site` | public | Astro `src/`, `src/content.toml`, `public/t.js`, `deploy/`, workflow `build.yml`, branch `deploy` | Dashboard: Compose (`content.toml`). Code: by hand. Branch `deploy`: Actions only | Actions (`main`), Raspberry Pi (`deploy`) |
| `vchudaev_dashboard` | public | The app, `scripts/*.rn`, `Tools/resume-gen` | Development by hand | The app itself: self-update and Rune scripts |

Cards with `visibility: private` go into a prompt only for a target that has `include_private`. Today that is one target: the cover letter, and it is saved in the private journey repo.

## Content: from facts to files

```mermaid
flowchart LR
    marty(["Marty<br/>notes, need"]) -- Capture --> cards["Fact cards<br/>journey/facts/*.md"]
    cards --> compose["Compose<br/>AI draft, diff, fact check, save"]
    compose --> rmd["Resume_*.md<br/>resume"]
    compose --> readme["README.md<br/>resume"]
    compose --> toml["src/content.toml<br/>site"]
    compose --> cover["CoverLetters/*.md<br/>journey, private"]
    rmd --> gen["resume-gen<br/>PDF + DOCX"]
    showcase["Showcase/<br/>resume, added by hand"]
    gen --> build
    rmd --> build["Astro build<br/>GitHub Actions"]
    readme --> build
    toml --> build
    showcase --> build
    build --> dist["dist<br/>HTML, /img, /resume"]
```

Compose only saves the file in the local clone. Publish is a separate step.

What the Astro build takes from `vchudaev_resume`:

| Source | Result on the site |
|---|---|
| `README.md`: Primary Info, Contact Info, Preferences | Name, e-mail, LinkedIn, location, the meta line |
| `README.md`: Skills, Experience, Education | Skills block and timeline |
| `README.md`: Full Resumes, `[PDF](…)` links | PDFs are copied to `/resume/`, the Resume (PDF) button |
| `Gamedev/Gameplay/Resume_Gameplay_Engineer.md` | Role line, SUMMARY, project bullets |
| `Showcase/**` | Screenshots resized to JPEG with a content hash in the name, in `/img/` |

All other parts of the home page (pitch, figures, games, captions) come from `src/content.toml` in the site repo.

## Publish and deploy

```mermaid
sequenceDiagram
    actor M as Marty
    participant D as Dashboard
    participant R as GitHub repo (site or resume)
    participant A as GitHub Actions
    participant B as branch deploy
    participant P as Raspberry Pi
    participant S as vchudaev.dev

    M->>D: Publish: files + commit message (a public repo asks first)
    D-->>B: git ls-remote origin deploy (sha before)
    D-->>S: GET / (page hash before)
    D->>R: git add, commit, push origin HEAD
    Note over R,A: site: a push to main starts the workflow.<br/>resume: notify-site.yml sends repository_dispatch resume-updated.<br/>Fallback: cron every 30 minutes.
    R->>A: trigger
    A-->>R: checkout site + resume
    A->>A: npm ci, astro check, astro build, sanity check
    A->>B: force-push dist (skipped if the files did not change)
    D-->>A: gh run list every 5 s (15 min at most)
    D-->>B: git ls-remote: did the sha change?
    P->>B: git fetch --depth 1 (timer, 5 min)
    P->>P: check index.html, new release folder, symlink switch
    D-->>S: GET / every 10 s until the hash changes (9 min at most)
    S-->>D: HTTP 200: stage Live
```

The Dashboard does not deploy. It pushes and then watches the other steps.

| # | Stage | Who does it | How the Dashboard knows it is done | Wait limit |
|---|---|---|---|---|
| 1 | Commit | Dashboard | `git commit` exits with 0 | |
| 2 | Push | Dashboard | `git push origin HEAD` exits with 0 | |
| 3 | Build | GitHub Actions | `gh run list` shows the run as completed | 15 min |
| 4 | Deploy branch | GitHub Actions | `git ls-remote origin deploy` returns a new sha | 40 s after the build, 35 min without `gh` |
| 5 | Pull | Raspberry Pi | The hash of the home page changes | 9 min |
| 6 | Live | nginx + Cloudflare | HTTP 200 | |

- Only `vchudaev_site` and `vchudaev_resume` deploy the site. For the other repos stages 3 to 6 are skipped.
- For the resume repo: if no `repository_dispatch` run appears in 150 s, the Dashboard waits for the cron build.
- The Pi keeps the last 5 releases in `/srv/portfolio/releases`. A broken build does not go live.
- A pull request in the site repo is built and checked, but it is not published to `deploy`.

## Mail updates the applications

```mermaid
sequenceDiagram
    actor M as Marty
    participant D as Dashboard
    participant G as Gmail IMAP
    participant R as mail_rules.rn (Rune)
    participant DB as dashboard.db
    participant F as Applications.md (journey)
    participant B as Busy Bar

    Note over M,D: App start (check on start) or the Check mail button
    D->>G: login (app password from the Keychain), EXAMINE INBOX
    D->>G: UID SEARCH SINCE 21 days TO contact@vchudaev.dev, uid > last_uid
    G-->>D: UID FETCH BODY.PEEK[] in chunks of 25 (300 at most)
    D->>R: classify(from, subject, body)
    R-->>D: rejected, interview, assessment, offer, applied, viewed or ""
    D->>D: match_row: company + role, makes a Proposal
    alt confident and auto_apply is on
        D->>DB: apply: stage, next step, due, note (history source: mail)
        D->>F: export the table
    else needs a decision
        D->>DB: pending proposal
        D-->>M: card on the Overview
        M->>D: Apply or Dismiss
        D->>DB: apply (if Apply)
        D->>F: export the table
    end
    D->>DB: last_uid, last_scan, mail log
    D->>B: POST /display/draw, the LED blinks
```

- The mailbox is opened with EXAMINE and BODY.PEEK. No message is marked as read or changed.
- `scripts/mail_rules.rn` decides what a message means. Rust code finds the row by company and role.
- Only a confident match is applied without a click. A late rejection does not reopen a row that has an offer.
- **Nothing goes to GitHub by itself.** `Applications.md` changes in the local clone. Marty pushes the journey repo from Publish.
- If `Applications.md` is edited by hand, the app imports it on the next load (history source `file`).

## Analytics and clicks

```mermaid
flowchart LR
    v(["Visitor browser<br/>page + /t.js"]) -- "GET /" --> cf["Cloudflare<br/>counts each request"]
    v -- "beacon /e/c/label" --> cf
    cf -- Tunnel --> ng["nginx on the Pi<br/>/e/ answers 204, stores nothing"]
    app["Dashboard, Analytics"] -- "GraphQL: httpRequestsAdaptiveGroups" --> cf
    app --> db[("dashboard.db<br/>daily totals")]
```

- The site sets no cookies and has no third-party tracker. `/t.js` obeys Do Not Track.
- A click on a link or a picture sends `navigator.sendBeacon('/e/c/<label>')`. Cloudflare counts it as a request.
- Cloudflare keeps about one month. The app saves the daily totals, so the history grows on the Mac.

## MCP, Busy Bar, self-update

**MCP server**

1. The same binary: `dashboard --mcp`, JSON-RPC over stdio. It uses the same files and the same database as the window.
2. The tool `publish` commits and pushes at once. It shows no confirmation and does not follow the deploy.

**Busy Bar**

1. The Dashboard sends `POST /display/draw` over USB (`10.0.4.20`), Wi-Fi or Busy Cloud.
2. `scripts/busybar.rn` builds the text.
3. When: on start, after a mail check (with the LED) and on a timer, 15 minutes by default.

**Self-update**

1. `build.rs` puts the commit hash into the binary.
2. On start: `git fetch origin` in the app repo, then a count of `HEAD..@{u}`.
3. Update and restart: `git pull --ff-only`, `scripts/build_app.sh`, `scripts/install.sh` replaces the installed copy, restart.
4. Local changes are never discarded. If a fast-forward is not possible, the update stops.

## Where data lives

| Data | Where | In git? |
|---|---|---|
| Fact cards | `vchudaev_journey/facts/*.md` | Yes, private |
| Applications, their history | `dashboard.db` | No |
| Applications, readable copy | `vchudaev_journey/Applications.md` (export on each save) | Yes, private |
| Mail state, pending proposals, mail log | `dashboard.db` | No |
| Daily site counters | `dashboard.db` | No |
| Settings, compose targets, style guide | `~/Library/Application Support/vchudaev-dashboard/settings.json` | No |
| Secrets | macOS Keychain, service `dev.vchudaev.portfolio-site-manager` | No |
| Built site | Branch `deploy`; on the Pi `/srv/portfolio/releases` | Only the `deploy` branch |

| Secret | Where | Used by |
|---|---|---|
| `anthropic`, `openai` | Keychain (or environment) | Compose, Capture |
| `imap-password` | Keychain | Mail check (Google app password) |
| `busybar-token` | Keychain | Busy Bar over Wi-Fi or Cloud |
| `cloudflare-analytics-token` | Keychain | Analytics, read only |
| `SITE_DISPATCH_TOKEN` | GitHub secret in the resume repo | Instant site build after a resume push |
| Tunnel credentials | `/etc/cloudflared` on the Pi | cloudflared |

The Pi holds no GitHub token: the site repo is public and the clone is anonymous. GitHub holds no SSH key for the Pi.

## Who starts what

| Event | Started by | What happens | Period |
|---|---|---|---|
| Dashboard start | Marty | git status of 4 repos, update check, mail check, Busy Bar sync | On start |
| Publish | Marty (or MCP `publish`) | commit + push to the chosen repo | By hand |
| Push to `vchudaev_site` main | git push | Workflow `Build site` | At once |
| Push to `vchudaev_resume` main | Workflow `Notify site` | `repository_dispatch: resume-updated` to the site repo | At once, if the token is set |
| Cron in the site repo | GitHub Actions | The same build. It picks up resume changes without the token | 30 min |
| `portfolio-deploy.timer` | systemd on the Pi | `deploy.sh`: fetch, check, symlink switch | 5 min |
| Busy Bar sync | Dashboard | Redraws the two lines | 15 min |
| Rebuild PDF and DOCX | Marty (or MCP) | `resume-gen` for each `Resume_*.md` | By hand |

Worst case from a resume push to the live site without the token: 30 min cron + build + 5 min timer.

## Known gaps

| What | Details |
|---|---|
| Story, Uses, Archive pages | The compose targets write `src/content/pages/*.md`, but the site has only `src/pages/index.astro`. The site does not read these files yet. |
| `mail.use_ai` | The setting exists, but the mail check does not use it. Only the Rune rules classify mail. |
| MCP `publish` | Pushes to a public repo with no confirmation. The only guard is the tool description. |
| Names | The app repo has the key `manager` in the settings, and the Keychain service has the old name. |

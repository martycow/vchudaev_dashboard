//! Follows one publish from the local commit to the live site.
//!
//! The pipeline for vchudaev.dev:
//! commit -> push -> GitHub Actions "Build site" -> `deploy` branch ->
//! Raspberry Pi timer pulls it -> nginx serves it behind Cloudflare.
//! Each stage reports to the UI, which shows it as a 3D scene.

use crate::shell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SITE_URL: &str = "https://vchudaev.dev/";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StageState {
    Waiting,
    Running,
    Done,
    Failed,
    Skipped,
}

pub struct StageInfo {
    pub title: &'static str,
    pub place: &'static str,
    pub about: &'static str,
}

pub const STAGES: [StageInfo; 6] = [
    StageInfo { title: "Commit", place: "This Mac", about: "git add + git commit" },
    StageInfo { title: "Push", place: "GitHub", about: "git push origin HEAD" },
    StageInfo { title: "Build", place: "GitHub Actions", about: "npm ci, astro check, astro build" },
    StageInfo { title: "Deploy branch", place: "deploy branch", about: "dist is force-pushed to the deploy branch" },
    StageInfo { title: "Pull", place: "Raspberry Pi", about: "portfolio-deploy.timer pulls every 5 min" },
    StageInfo { title: "Live", place: "vchudaev.dev", about: "nginx behind Cloudflare Tunnel" },
];

pub struct Update {
    pub stage: usize,
    pub state: StageState,
    pub detail: String,
}

pub struct Job {
    pub kind: String,
    pub repo: PathBuf,
    pub site_repo: PathBuf,
    pub files: Vec<String>,
    pub message: String,
    pub push: bool,
}

/// What the UI keeps about the run in progress.
pub struct Run {
    pub kind: String,
    pub demo: bool,
    pub states: [StageState; 6],
    pub details: [String; 6],
    /// UI time when each stage last changed.
    pub changed: [f64; 6],
    pub started: f64,
    pub finished: Option<f64>,
    pub open: bool,
}

impl Run {
    pub fn new(kind: &str, demo: bool, now: f64) -> Run {
        Run {
            kind: kind.into(),
            demo,
            states: [StageState::Waiting; 6],
            details: Default::default(),
            changed: [now; 6],
            started: now,
            finished: None,
            open: true,
        }
    }

    pub fn apply(&mut self, u: Update, now: f64) {
        if u.stage < 6 {
            if self.states[u.stage] != u.state {
                self.changed[u.stage] = now;
            }
            self.states[u.stage] = u.state;
            self.details[u.stage] = u.detail;
        }
        let over = self.failed() || self.states.iter().all(|s| matches!(s, StageState::Done | StageState::Skipped));
        if over && self.finished.is_none() {
            self.finished = Some(now);
        }
    }

    pub fn failed(&self) -> bool {
        self.states.contains(&StageState::Failed)
    }

    pub fn success(&self) -> bool {
        self.finished.is_some() && !self.failed()
    }

    /// The stage the package is at or flying to.
    pub fn current(&self) -> usize {
        self.states.iter().rposition(|s| *s != StageState::Waiting).unwrap_or(0)
    }
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn site_fingerprint() -> Option<(u64, u16, u128)> {
    use std::hash::{Hash, Hasher};
    let t = Instant::now();
    let mut resp = ureq::get(SITE_URL).header("Cache-Control", "no-cache").call().ok()?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut h);
    Some((h.finish(), status, t.elapsed().as_millis()))
}

fn deploy_branch_sha(site_repo: &Path) -> Option<String> {
    let out = shell::git(&["ls-remote", "origin", "deploy"], site_repo);
    out.ok().then(|| out.stdout.split_whitespace().next().unwrap_or("").to_string()).filter(|s| !s.is_empty())
}

/// "owner/name" of the origin remote.
fn slug(repo: &Path) -> Option<String> {
    let out = shell::git(&["remote", "get-url", "origin"], repo);
    let url = out.stdout.trim().trim_end_matches(".git").to_string();
    let tail = url.rsplit_once("github.com").map(|(_, t)| t.trim_start_matches([':', '/']).to_string())?;
    (tail.split('/').count() == 2).then_some(tail)
}

/// Runs the whole pipeline. `publish_done` gets the git log once the local part is over,
/// so the rest of the app can refresh while the remote stages go on.
pub fn run(job: Job, send: &dyn Fn(Update), publish_done: &dyn Fn(Result<String, String>)) {
    use StageState::*;
    let up = |stage: usize, state: StageState, detail: &str| send(Update { stage, state, detail: detail.into() });
    let deploys = matches!(job.kind.as_str(), "site" | "resume");
    let before_branch = if deploys && job.push { deploy_branch_sha(&job.site_repo) } else { None };
    let before_site = if deploys && job.push { site_fingerprint() } else { None };

    up(0, Running, &format!("{} files", job.files.len()));
    let pushed_at = chrono::Utc::now();
    let result = shell::publish(&job.repo, &job.files, &job.message, job.push);
    let head = shell::git(&["rev-parse", "HEAD"], &job.repo).stdout.trim().to_string();
    match &result {
        Ok(_) => {
            up(0, Done, &format!("commit {}", short(&head)));
            up(1, if job.push { Done } else { Skipped }, if job.push { "origin is up to date" } else { "commit only" });
        }
        Err(log) => {
            let pushing = log.contains("$ git push");
            if pushing {
                up(0, Done, &format!("commit {}", short(&head)));
                up(1, Failed, "git push failed");
            } else {
                up(0, Failed, "git commit failed");
            }
        }
    }
    let ok = result.is_ok();
    publish_done(result);
    if !ok || !job.push || !deploys {
        for i in 2..6 {
            if ok {
                up(i, Skipped, if deploys { "not pushed" } else { "this repo does not deploy" });
            }
        }
        return;
    }
    remote(&job, &head, pushed_at, before_branch, before_site, &up);
}

fn remote(
    job: &Job,
    head: &str,
    pushed_at: chrono::DateTime<chrono::Utc>,
    before_branch: Option<String>,
    before_site: Option<(u64, u16, u128)>,
    up: &dyn Fn(usize, StageState, &str),
) {
    use StageState::*;
    // Stage 2: the Actions run.
    up(2, Running, "waiting for the workflow to start");
    let site_slug = slug(&job.site_repo);
    let has_gh = shell::which("gh").is_some();
    let started = Instant::now();
    let mut build_ok = None;
    if let (Some(slug), true) = (&site_slug, has_gh) {
        let since = pushed_at - chrono::Duration::seconds(20);
        while started.elapsed() < Duration::from_secs(15 * 60) {
            let out = shell::run(
                "gh",
                &["run", "list", "-R", slug, "--limit", "8", "--json", "databaseId,status,conclusion,headSha,createdAt,event"],
                None,
                None,
            );
            let runs: Vec<serde_json::Value> = serde_json::from_str(&out.stdout).unwrap_or_default();
            let mine = runs.iter().find(|r| {
                let created = r["createdAt"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                let fresh = created.is_some_and(|c| c >= since);
                if job.kind == "site" { r["headSha"].as_str() == Some(head) } else { fresh && r["event"].as_str() != Some("schedule") }
            });
            if let Some(r) = mine {
                let id = r["databaseId"].as_u64().unwrap_or(0);
                match r["status"].as_str().unwrap_or("") {
                    "completed" => {
                        let c = r["conclusion"].as_str().unwrap_or("?");
                        build_ok = Some(c == "success");
                        up(2, if c == "success" { Done } else { Failed }, &format!("run #{id}: {c}"));
                        break;
                    }
                    s => up(2, Running, &format!("run #{id}: {} · {}s", s.replace('_', " "), started.elapsed().as_secs())),
                }
            } else if !out.ok() {
                up(2, Running, "gh could not list runs; watching the deploy branch");
                break;
            } else if job.kind == "resume" && started.elapsed() > Duration::from_secs(150) {
                // The resume repo starts the site build by repository_dispatch; if none came, the cron build will.
                up(2, Running, "no dispatch run seen; waiting for the scheduled build");
                break;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    } else {
        up(2, Running, "gh is not installed; watching the deploy branch");
    }
    if build_ok == Some(false) {
        return;
    }

    // Stage 3: the deploy branch moves when the build output changed.
    if build_ok == Some(true) {
        up(3, Running, "reading the deploy branch");
    }
    let wait_branch = if build_ok == Some(true) { Duration::from_secs(40) } else { Duration::from_secs(35 * 60) };
    let t = Instant::now();
    let mut moved = None;
    loop {
        let now = deploy_branch_sha(&job.site_repo);
        if now.is_some() && now != before_branch {
            moved = now;
            break;
        }
        if t.elapsed() > wait_branch {
            break;
        }
        std::thread::sleep(Duration::from_secs(if build_ok.is_some() { 5 } else { 15 }));
    }
    let Some(sha) = moved else {
        if build_ok == Some(true) {
            up(3, Done, "dist did not change");
            up(4, Skipped, "nothing new to pull");
            up(5, Done, "the site is already up to date");
        } else {
            up(2, Failed, "no build finished in 35 min");
        }
        return;
    };
    if build_ok.is_none() {
        up(2, Done, "build finished");
    }
    up(3, Done, &format!("deploy @ {}", short(&sha)));

    // Stage 4 and 5: the Pi pulls on a 5 min timer; the page changes when it has.
    up(4, Running, "waiting for the 5 min timer");
    let t = Instant::now();
    loop {
        if let Some((hash, status, ms)) = site_fingerprint() {
            let changed = before_site.is_none_or(|(h, _, _)| h != hash);
            if changed && status == 200 {
                up(4, Done, &format!("pulled after {}s", t.elapsed().as_secs()));
                up(5, Done, &format!("HTTP {status} in {ms} ms"));
                return;
            }
        }
        if t.elapsed() > Duration::from_secs(9 * 60) {
            // The page can stay byte-identical when the change is on another page.
            up(4, Done, "timer window passed");
            match site_fingerprint() {
                Some((_, 200, ms)) => up(5, Done, &format!("HTTP 200 in {ms} ms (home page unchanged)")),
                Some((_, s, _)) => up(5, Failed, &format!("HTTP {s}")),
                None => up(5, Failed, "the site does not answer"),
            }
            return;
        }
        up(4, Running, &format!("waiting for the 5 min timer · {}s", t.elapsed().as_secs()));
        std::thread::sleep(Duration::from_secs(10));
    }
}

/// A dry run with made-up timings: shows the animation, touches nothing.
pub fn demo(send: &dyn Fn(Update)) {
    use StageState::*;
    let up = |stage: usize, state: StageState, detail: &str| send(Update { stage, state, detail: detail.into() });
    let steps: [(&str, &str, u64); 6] = [
        ("3 files", "commit 4f2a9c1", 1400),
        ("git push origin HEAD", "origin is up to date", 1800),
        ("run #1287: in progress", "run #1287: success", 3600),
        ("reading the deploy branch", "deploy @ 9be01d7", 1600),
        ("waiting for the 5 min timer", "pulled after 212s", 3200),
        ("checking the page", "HTTP 200 in 84 ms", 1400),
    ];
    for (i, (running, done, ms)) in steps.into_iter().enumerate() {
        up(i, Running, running);
        std::thread::sleep(Duration::from_millis(ms));
        up(i, Done, done);
    }
}

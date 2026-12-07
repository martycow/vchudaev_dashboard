//! Self-update: the app is built from its own git repo. When new commits land
//! on the tracked branch, it can pull them, rebuild itself and restart.

use crate::shell;
use std::path::Path;

pub const BUILD_HASH: &str = env!("VSM_GIT_HASH");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default)]
pub struct UpdateInfo {
    pub has_remote: bool,
    pub head: String,
    pub behind: u32,
    /// Commits that would be pulled, newest first.
    pub log: String,
    /// The working copy is ahead of the running binary (pulled by hand).
    pub needs_rebuild: bool,
    pub error: Option<String>,
}

impl UpdateInfo {
    pub fn available(&self) -> bool {
        self.behind > 0 || self.needs_rebuild
    }
}

pub fn check(repo: &Path) -> UpdateInfo {
    let mut info = UpdateInfo::default();
    if !repo.join(".git").exists() {
        info.error = Some(format!("{} is not a git repository.", repo.display()));
        return info;
    }
    info.head = shell::git(&["rev-parse", "--short", "HEAD"], repo).stdout;
    info.needs_rebuild = BUILD_HASH != "unknown" && !info.head.is_empty() && info.head != BUILD_HASH;
    info.has_remote = shell::git(&["remote", "get-url", "origin"], repo).ok();
    if !info.has_remote {
        return info;
    }
    let fetch = shell::git(&["fetch", "--quiet", "origin"], repo);
    if !fetch.ok() {
        info.error = Some(format!("git fetch failed: {}", fetch.combined()));
        return info;
    }
    let count = shell::git(&["rev-list", "--count", "HEAD..@{u}"], repo);
    if count.ok() {
        info.behind = count.stdout.trim().parse().unwrap_or(0);
        if info.behind > 0 {
            info.log = shell::git(&["log", "--format=%h %s", "-n", "12", "HEAD..@{u}"], repo).stdout;
        }
    }
    info
}

fn bundle_path() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(|p| p.to_path_buf())
}

/// Pulls (fast-forward only) and rebuilds. Local changes are never discarded:
/// a pull that cannot fast-forward stops with the git message.
pub fn install(repo: &Path, behind: u32, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    if behind > 0 {
        log("$ git pull --ff-only");
        let pull = shell::git(&["pull", "--ff-only"], repo);
        log(&pull.combined());
        if !pull.ok() {
            return Err("git pull failed. Resolve it in the repo, then try again.".into());
        }
    }
    let build = if bundle_path().is_some() {
        log("$ scripts/build_app.sh");
        shell::run("/bin/bash", &["scripts/build_app.sh"], Some(repo), None)
    } else if cfg!(debug_assertions) {
        log("$ cargo build");
        shell::run("cargo", &["build"], Some(repo), None)
    } else {
        log("$ cargo build --release");
        shell::run("cargo", &["build", "--release"], Some(repo), None)
    };
    let tail: Vec<&str> = build.stderr.lines().rev().take(12).collect();
    log(&tail.into_iter().rev().collect::<Vec<_>>().join("\n"));
    if !build.ok() {
        return Err("The build failed. The running version stays in place.".into());
    }
    Ok(())
}

/// Starts the freshly built app and ends this process.
pub fn restart() -> ! {
    if let Some(bundle) = bundle_path() {
        let _ = std::process::Command::new("/usr/bin/open").arg("-n").arg(bundle).spawn();
    } else if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    std::process::exit(0)
}

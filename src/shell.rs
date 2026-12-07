//! Running git and other tools. GUI apps start with a minimal PATH, so the
//! usual Homebrew and user bin folders are added.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default)]
pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == 0
    }
    pub fn combined(&self) -> String {
        [self.stdout.as_str(), self.stderr.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n")
    }
}

pub fn path_env() -> String {
    let home = dirs::home_dir().map(|h| h.to_string_lossy().to_string()).unwrap_or_default();
    let current = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    format!(
        "/opt/homebrew/bin:/usr/local/bin:{home}/.local/bin:{home}/.cargo/bin:{home}/.npm-global/bin:{current}"
    )
}

pub fn which(tool: &str) -> Option<String> {
    path_env().split(':').map(|d| format!("{d}/{tool}")).find(|p| Path::new(p).is_file())
}

pub fn run(program: &str, args: &[&str], cwd: Option<&Path>, input: Option<&str>) -> Output {
    let exe = if program.starts_with('/') { program.to_string() } else { which(program).unwrap_or(program.into()) };
    let mut cmd = Command::new(&exe);
    cmd.args(args)
        .env("PATH", path_env())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Output { status: -1, stdout: String::new(), stderr: format!("Cannot run {exe}: {e}") },
    };
    if let Some(mut stdin) = child.stdin.take() {
        if let Some(text) = input {
            let text = text.to_string();
            // Write from a thread: a large prompt must not block on a full pipe.
            std::thread::spawn(move || {
                let _ = stdin.write_all(text.as_bytes());
            });
        }
    }
    match child.wait_with_output() {
        Ok(o) => Output {
            status: o.status.code().unwrap_or(-1),
            // Keep leading spaces: `git status --porcelain` lines start with one.
            stdout: String::from_utf8_lossy(&o.stdout).trim_end().to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).trim_end().to_string(),
        },
        Err(e) => Output { status: -1, stdout: String::new(), stderr: e.to_string() },
    }
}

pub fn git(args: &[&str], repo: &Path) -> Output {
    run("git", args, Some(repo), None)
}

#[derive(Clone, Debug, Default)]
pub struct ChangedFile {
    pub code: String,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct RepoStatus {
    pub kind: String,
    pub path: String,
    pub exists: bool,
    pub branch: String,
    pub remote: String,
    pub ahead: u32,
    pub behind: u32,
    pub changed: Vec<ChangedFile>,
    pub last_commit: String,
}

pub fn repo_status(kind: &str, path: &Path) -> RepoStatus {
    let mut s = RepoStatus { kind: kind.into(), path: path.to_string_lossy().into(), ..Default::default() };
    if !path.join(".git").exists() {
        return s;
    }
    s.exists = true;
    s.branch = git(&["rev-parse", "--abbrev-ref", "HEAD"], path).stdout;
    s.remote = git(&["remote", "get-url", "origin"], path).stdout;
    let counts = git(&["rev-list", "--left-right", "--count", "HEAD...@{u}"], path);
    if counts.ok() {
        let mut it = counts.stdout.split_whitespace();
        s.ahead = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        s.behind = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    }
    s.last_commit = git(&["log", "-1", "--format=%h %s (%cr)"], path).stdout;
    let st = git(&["status", "--porcelain", "-uall"], path);
    for line in st.stdout.lines() {
        if line.len() < 4 {
            continue;
        }
        let mut p = line[3..].to_string();
        if let Some((_, to)) = p.split_once(" -> ") {
            p = to.to_string();
        }
        s.changed.push(ChangedFile { code: line[..2].to_string(), path: p.trim_matches('"').to_string() });
    }
    s
}

/// git add + commit + push for the listed files of one repo.
pub fn publish(repo: &Path, files: &[String], message: &str, push: bool) -> Result<String, String> {
    if files.is_empty() || message.trim().is_empty() {
        return Err("Files and a commit message are required.".into());
    }
    let mut log = String::new();
    let mut args = vec!["add", "-A", "--"];
    args.extend(files.iter().map(|s| s.as_str()));
    let add = git(&args, repo);
    log += &format!("$ git add ({} files)\n{}\n", files.len(), add.combined());
    if !add.ok() {
        return Err(log);
    }
    let mut args = vec!["commit", "-m", message, "--"];
    args.extend(files.iter().map(|s| s.as_str()));
    let commit = git(&args, repo);
    log += &format!("$ git commit\n{}\n", commit.combined());
    if !commit.ok() {
        return Err(log);
    }
    if push {
        let p = git(&["push", "origin", "HEAD"], repo);
        log += &format!("$ git push origin HEAD\n{}\n", p.combined());
        if !p.ok() {
            return Err(log);
        }
    }
    Ok(log)
}

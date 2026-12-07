//! What the window remembers between frames, and the background jobs.

use crate::analytics::Report;
use crate::model::{Card, JobApplication, Store};
use crate::script::GlassScript;
use crate::shell::{self, RepoStatus};
use bevy::prelude::Resource;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

pub const SECTIONS: [&str; 7] = ["overview", "applications", "cards", "compose", "site", "publish", "analytics"];

/// Results of background work, sent to the window.
pub enum Msg {
    Toast(String, bool),
    Repos(Vec<RepoStatus>),
    ComposeDelta(String),
    ComposeDone(Result<String, String>),
    Published(Result<String, String>),
    Regenerated(Result<String, String>),
    SiteBuilt(String),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: f64,
}

#[derive(Default)]
pub struct AppsUi {
    /// The application in the editor, as it was when it was opened. The typed fields live in `Dash::ui`.
    pub draft: Option<JobApplication>,
}

#[derive(Default)]
pub struct CardsUi {
    pub draft: Option<Card>,
    pub opened: f64,
}

#[derive(Default)]
pub struct ComposeUi {
    pub busy: bool,
    pub started: f64,
}

#[derive(Default)]
pub struct SiteUi {
    pub doc: Option<crate::site::SiteDoc>,
    pub error: Option<String>,
    pub report: String,
    pub building: bool,
}

#[derive(Default)]
pub struct PublishUi {
    pub confirm: Option<String>,
    pub pushing: Option<String>,
    pub regenerating: bool,
}

#[derive(Resource)]
pub struct Script(pub GlassScript);

#[derive(Resource)]
pub struct Dash {
    pub store: Store,
    pub section: String,
    pub section_since: f64,
    pub now: f64,
    pub dark: bool,
    pub fonts_ready: bool,
    pub tx: Sender<Msg>,
    rx: Mutex<Receiver<Msg>>,
    pub toasts: Vec<Toast>,
    pub repos: Vec<RepoStatus>,
    pub report: Report,
    /// The sidebar pill: where it left from, and when.
    pub pill_from: f32,
    pub pill_at: f32,
    pub pill_since: f64,
    pub apps: AppsUi,
    pub cards: CardsUi,
    pub compose: ComposeUi,
    pub site: SiteUi,
    pub publish: PublishUi,
    /// Everything the script's controls hold: search text, chosen tabs, the fields of the
    /// editors. The script reads it as `data.ui` and names a key in a node's `bind`.
    pub ui: serde_json::Map<String, serde_json::Value>,
}

fn system_is_dark() -> bool {
    match std::env::var("GLASS_APPEARANCE").as_deref() {
        Ok("light") => false,
        Ok("dark") => true,
        _ => shell::run("defaults", &["read", "-g", "AppleInterfaceStyle"], None, None).stdout.contains("Dark"),
    }
}

impl Dash {
    pub fn new() -> Dash {
        let (tx, rx) = channel();
        let section = std::env::var("GLASS_SECTION").ok().filter(|s| SECTIONS.contains(&s.as_str())).unwrap_or_else(|| "overview".into());
        Dash {
            store: Store::load(),
            section,
            section_since: 0.0,
            now: 0.0,
            dark: system_is_dark(),
            fonts_ready: false,
            tx,
            rx: Mutex::new(rx),
            toasts: vec![],
            repos: vec![],
            report: Report::load(),
            pill_from: -1.0,
            pill_at: -1.0,
            pill_since: 0.0,
            apps: AppsUi::default(),
            cards: CardsUi::default(),
            compose: ComposeUi::default(),
            site: SiteUi::default(),
            publish: PublishUi::default(),
            ui: Default::default(),
        }
    }

    pub fn text(&self, key: &str) -> String {
        self.ui.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    pub fn flag(&self, key: &str) -> bool {
        self.ui.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    pub fn go(&mut self, section: &str) {
        if self.section != section {
            self.section = section.to_string();
            self.section_since = self.now;
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        let text: String = text.into();
        let text = text.lines().next().unwrap_or("").to_string();
        self.toasts.push(Toast { text, error, born: self.now });
    }

    /// Shows the outcome of a core call as a toast. True when it worked.
    pub fn report<T>(&mut self, result: Result<T, String>, done: &str) -> bool {
        match result {
            Ok(_) => {
                self.toast(done, false);
                true
            }
            Err(e) => {
                self.toast(e, true);
                false
            }
        }
    }

    pub fn reload(&mut self) {
        self.store.reload_cards();
        self.store.reload_applications();
        self.report = Report::load();
        self.site.doc = None;
        self.refresh_repos();
    }

    pub fn refresh_repos(&self) {
        let settings = self.store.settings.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let repos = crate::model::REPOS.iter().map(|kind| shell::repo_status(kind, &settings.repo_path(kind))).collect();
            let _ = tx.send(Msg::Repos(repos));
        });
    }

    /// Takes what the background jobs sent.
    pub fn poll(&mut self) {
        let messages: Vec<Msg> = self.rx.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for msg in messages {
            match msg {
                Msg::Toast(text, error) => self.toast(text, error),
                Msg::Repos(repos) => self.repos = repos,
                Msg::ComposeDelta(text) => {
                    self.ui.insert("compose.output".into(), text.into());
                }
                Msg::ComposeDone(result) => {
                    self.compose.busy = false;
                    match result {
                        Ok(text) => {
                            self.ui.insert("compose.output".into(), text.into());
                            self.toast("The draft is ready. Read it, then save it to the file.", false);
                        }
                        Err(e) => self.toast(e, true),
                    }
                }
                Msg::Published(result) => {
                    self.publish.pushing = None;
                    self.report(result, "Pushed to GitHub.");
                    self.refresh_repos();
                }
                Msg::Regenerated(result) => {
                    self.publish.regenerating = false;
                    self.report(result, "PDF and DOCX are rebuilt.");
                    self.refresh_repos();
                }
                Msg::SiteBuilt(text) => {
                    self.site.building = false;
                    self.site.report = text;
                }
            }
        }
        let now = self.now;
        self.toasts.retain(|t| now - t.born < if t.error { 7.0 } else { 3.5 });
    }

    // Numbers for the overview.

    pub fn talks(&self) -> usize {
        self.store.applications.rows.iter().filter(|r| r.stage == "interview" || r.stage == "assessment").count()
    }

    pub fn offers(&self) -> usize {
        self.store.applications.rows.iter().filter(|r| r.stage == "offer").count()
    }

    pub fn reply_rate(&self) -> usize {
        let rows = &self.store.applications.rows;
        if rows.is_empty() {
            return 0;
        }
        let replied = rows.iter().filter(|r| r.stage != "applied" && r.stage != "no reply").count();
        (replied as f32 / rows.len() as f32 * 100.0).round() as usize
    }

    pub fn changed_files(&self) -> usize {
        self.repos.iter().map(|r| r.changed.len()).sum()
    }
}

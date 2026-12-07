//! What the window remembers between frames, and the background jobs.

use crate::analytics::Report;
use crate::mail::{MailReport, MailState, Proposal};
use crate::model::today;
use crate::scripting::{self, Script as Rules};
use crate::model::{Card, JobApplication, Store};
use crate::script::GlassScript;
use crate::shell::{self, RepoStatus};
use bevy::prelude::Resource;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

pub const SECTIONS: [&str; 10] = ["overview", "applications", "cards", "compose", "site", "publish", "analytics", "mail", "flow", "settings"];

/// The Keychain accounts that Settings can fill.
pub const SECRETS: [&str; 5] = [crate::keychain::ANTHROPIC, crate::keychain::OPENAI, crate::keychain::IMAP, crate::keychain::BUSYBAR, crate::analytics::TOKEN_ACCOUNT];

/// Results of background work, sent to the window.
pub enum Msg {
    Toast(String, bool),
    Repos(Vec<RepoStatus>),
    ComposeDelta(String),
    ComposeDone(Result<String, String>),
    Published(Result<String, String>),
    Regenerated(Result<String, String>),
    SiteBuilt(String),
    Update(crate::selfupdate::UpdateInfo),
    UpdateInstalled(Result<(), String>),
    Analytics(Result<Report, String>),
    Mail(Result<(MailState, Vec<Proposal>, usize), String>),
    Bar(Result<String, String>),
    Deploy(crate::deploy::Update),
    Secrets(Vec<(String, bool)>),
    /// A line for a place on a screen: the key in `Dash::ui`, then the text.
    Status(String, String),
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
    /// What macOS itself is set to; `dark` follows it unless Settings says otherwise.
    pub system_dark: bool,
    /// The look preferences as they are on disk, to save them only when they change.
    prefs_saved: String,
    pub fonts_ready: bool,
    /// The typeface the fonts were last loaded for.
    pub fonts_for: String,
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
    /// What the last look at the app's own repository found.
    pub update: Option<crate::selfupdate::UpdateInfo>,
    pub update_busy: bool,
    pub mail_state: MailState,
    pub mail_busy: bool,
    pub mail_report: Option<MailReport>,
    /// Applications that mail changed or asked about since the last check; the Busy Bar shows it.
    pub new_mail: usize,
    pub bar_last_sync: f64,
    /// The publish that is on its way to the live site, or the last one.
    pub deploy: Option<crate::deploy::Run>,
    /// Which Keychain accounts hold a value. Empty until Settings asks.
    pub secrets: std::collections::BTreeMap<String, bool>,
    pub secrets_asked: bool,
    /// The settings as the fields of Settings last saw them.
    cfg_seen: String,
    /// Everything the script's controls hold: search text, chosen tabs, the fields of the
    /// editors. The script reads it as `data.ui` and names a key in a node's `bind`.
    pub ui: serde_json::Map<String, serde_json::Value>,
}

/// Where the look preferences are kept, next to the settings.
pub fn prefs_file() -> std::path::PathBuf {
    crate::model::Settings::data_dir().join("glass.json")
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
        // The look preferences: the keys "prefs.*" of the controls.
        let mut ui = serde_json::Map::new();
        if let Some(saved) = std::fs::read_to_string(prefs_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&t).ok()) {
            for (key, value) in saved {
                ui.insert(format!("prefs.{key}"), value);
            }
        }
        let system_dark = system_is_dark();
        let mut dash = Dash {
            store: Store::load(),
            section,
            section_since: 0.0,
            now: 0.0,
            dark: system_dark,
            system_dark,
            prefs_saved: String::new(),
            fonts_ready: false,
            fonts_for: String::new(),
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
            update: None,
            update_busy: false,
            mail_state: MailState::load(),
            mail_busy: false,
            mail_report: None,
            new_mail: 0,
            bar_last_sync: 0.0,
            deploy: None,
            secrets: Default::default(),
            secrets_asked: false,
            cfg_seen: String::new(),
            ui,
        };
        dash.prefs_saved = dash.prefs().to_string();
        dash.seed_cfg();
        dash
    }

    /// The look preferences, as the script gets them: "prefs.blur" becomes `blur`.
    pub fn prefs(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        for (key, value) in &self.ui {
            if let Some(name) = key.strip_prefix("prefs.") {
                out.insert(name.to_string(), value.clone());
            }
        }
        serde_json::Value::Object(out)
    }

    /// Writes the preferences to disk when they changed. Snapshots never write.
    pub fn save_prefs(&mut self) {
        let prefs = self.prefs();
        let now = prefs.to_string();
        if now == self.prefs_saved {
            return;
        }
        self.prefs_saved = now;
        if std::env::var("GLASS_SNAPSHOT").is_err() {
            if let Ok(text) = serde_json::to_string_pretty(&prefs) {
                let _ = std::fs::write(prefs_file(), text);
            }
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
        self.refresh_analytics();
    }

    pub fn refresh_repos(&self) {
        let settings = self.store.settings.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let repos = crate::model::REPOS.iter().map(|kind| shell::repo_status(kind, &settings.repo_path(kind))).collect();
            let _ = tx.send(Msg::Repos(repos));
        });
    }

    // ---- Settings: every value of settings.json is a control value "cfg.<path>".

    /// Copies the settings into the controls of Settings.
    pub fn seed_cfg(&mut self) {
        self.ui.retain(|key, _| !key.starts_with("cfg."));
        let json = serde_json::to_value(&self.store.settings).unwrap_or_default();
        flatten("cfg", &json, &mut self.ui);
        self.cfg_seen = json.to_string();
    }

    /// Saves what the controls of Settings hold. Something else changed the settings
    /// (an action, another part of the app): then the controls follow.
    pub fn sync_cfg(&mut self) {
        let mut json = serde_json::to_value(&self.store.settings).unwrap_or_default();
        if json.to_string() != self.cfg_seen {
            self.seed_cfg();
            return;
        }
        if !unflatten("cfg", &mut json, &self.ui) {
            return;
        }
        if let Ok(settings) = serde_json::from_value::<crate::model::Settings>(json.clone()) {
            self.store.settings = settings;
            self.store.settings.save();
            self.cfg_seen = serde_json::to_value(&self.store.settings).unwrap_or_default().to_string();
        }
    }

    /// Asks the Keychain, once, which secrets are stored.
    pub fn ask_secrets(&mut self) {
        if self.secrets_asked {
            return;
        }
        self.secrets_asked = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Secrets(SECRETS.iter().map(|a| (a.to_string(), crate::keychain::has(a))).collect()));
        });
    }

    /// Runs a slow job; its one line lands in `Dash::ui[key]`, for the screen to show.
    pub fn job(&mut self, key: &str, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
        self.ui.insert(key.to_string(), "Working…".into());
        let tx = self.tx.clone();
        let key = key.to_string();
        std::thread::spawn(move || {
            let line = match job() {
                Ok(text) => text,
                Err(e) => format!("Problem: {e}"),
            };
            let _ = tx.send(Msg::Status(key, line));
        });
    }

    fn scripts_dir(&self) -> std::path::PathBuf {
        self.store.settings.repo_path("manager").join("scripts")
    }

    // ---- Mail

    /// Reads new mail (read-only) and works out what it means for the applications.
    pub fn check_mail(&mut self) {
        if self.mail_busy {
            return;
        }
        if !self.store.settings.mail.enabled {
            self.toast("Mail check is off. Turn it on in Settings, Mail.", true);
            return;
        }
        self.mail_busy = true;
        let settings = self.store.settings.mail.clone();
        let mut state = self.mail_state.clone();
        let doc = self.store.applications.clone();
        let dir = self.scripts_dir();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = crate::mail::fetch(&settings, &mut state).map(|messages| {
                let rules = Rules::load(&dir, "mail_rules.rn", scripting::MAIL_RULES);
                let proposals = crate::mail::analyze(&messages, &doc, &rules);
                (state, proposals, messages.len())
            });
            let _ = tx.send(Msg::Mail(result));
        });
    }

    fn follow_up_days(&self) -> i64 {
        Rules::load(&self.scripts_dir(), "mail_rules.rn", scripting::MAIL_RULES).follow_up_days()
    }

    fn mail_done(&mut self, result: Result<(MailState, Vec<Proposal>, usize), String>) {
        self.mail_busy = false;
        let (state, proposals, scanned) = match result {
            Ok(v) => v,
            Err(e) => {
                self.mail_report = Some(MailReport { error: Some(e.clone()), ..Default::default() });
                self.toast(e, true);
                return;
            }
        };
        self.mail_state.uid_validity = state.uid_validity;
        self.mail_state.last_uid = state.last_uid;
        self.mail_state.last_scan = today();
        self.store.reload_applications();
        let days = self.follow_up_days();
        let auto = self.store.settings.mail.auto_apply;
        let mut report = MailReport { scanned, ..Default::default() };
        for p in proposals {
            if auto && p.confident {
                if let Some(line) = crate::mail::apply(&p, &mut self.store.applications, days) {
                    self.mail_state.note(format!("{}  {line}", today()));
                    report.applied.push(line);
                    continue;
                }
            }
            if !self.mail_state.pending.iter().any(|x| x.uid == p.uid) {
                self.mail_state.pending.push(p);
                report.queued += 1;
            }
        }
        if !report.applied.is_empty() {
            self.store.applications.set_last_scanned(&today());
            if let Err(e) = self.store.save_applications_as("mail") {
                self.toast(e, true);
            }
        }
        self.mail_state.save();
        self.new_mail = report.applied.len() + report.queued;
        if self.new_mail > 0 {
            self.toast(format!("Mail: {scanned} new, {} applied, {} to review.", report.applied.len(), report.queued), false);
            self.sync_busybar(true);
        } else {
            self.toast(format!("Mail checked: {scanned} new messages, nothing to change."), false);
        }
        self.mail_report = Some(report);
    }

    /// Carries out what one message proposes.
    pub fn apply_proposal(&mut self, uid: u32) {
        let Some(i) = self.mail_state.pending.iter().position(|p| p.uid == uid) else { return };
        let p = self.mail_state.pending.remove(i);
        self.store.reload_applications();
        let days = self.follow_up_days();
        match crate::mail::apply(&p, &mut self.store.applications, days) {
            Some(line) => {
                self.mail_state.note(format!("{}  {line}", today()));
                let saved = self.store.save_applications_as("mail");
                self.report(saved, &line);
            }
            None => {
                // Nothing was changed, so the message stays in the list.
                self.mail_state.pending.insert(i, p);
                self.toast("This message fits no row. Edit the application by hand, then dismiss it.", true);
                return;
            }
        }
        self.mail_state.save();
        self.sync_busybar(false);
    }

    pub fn dismiss_proposal(&mut self, uid: u32) {
        self.mail_state.pending.retain(|p| p.uid != uid);
        self.mail_state.save();
    }

    // ---- Busy Bar

    /// The two lines and the colour that `busybar.rn` gives for the job search as it is now.
    pub fn bar_headline(&self) -> Result<(String, String, String), String> {
        let overdue = self.store.overdue();
        let (company, due) = overdue.first().map(|r| (r.company.clone(), r.due.clone())).unwrap_or_default();
        let interviews = self.store.applications.rows.iter().filter(|r| r.stage == "interview").count();
        Rules::load(&self.scripts_dir(), "busybar.rn", scripting::BUSYBAR).headline(overdue.len() as i64, self.store.active().len() as i64, interviews as i64, &company, &due, self.new_mail as i64)
    }

    pub fn sync_busybar(&mut self, blink: bool) {
        if !self.store.settings.busy_bar.enabled {
            return;
        }
        self.bar_last_sync = self.now;
        let (top, bottom, color) = match self.bar_headline() {
            Ok(v) => v,
            Err(e) => {
                self.ui.insert("bar.status".into(), format!("busybar.rn: {e}").into());
                return;
            }
        };
        let s = self.store.settings.busy_bar.clone();
        let blink = blink && s.blink_on_mail;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Bar(crate::busybar::draw(&s, &top, &bottom, &color, blink).map(|_| format!("Shown: {top} / {bottom}"))));
        });
    }

    /// Reads fresh site counters from Cloudflare, when a token is in the Keychain.
    pub fn refresh_analytics(&self) {
        let a = self.store.settings.analytics.clone();
        if !a.enabled {
            return;
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let Some(token) = crate::keychain::get(crate::analytics::TOKEN_ACCOUNT) else { return };
            let zone = if a.zone_id.trim().is_empty() { crate::analytics::zone_id(&token, a.domain.trim()) } else { Ok(a.zone_id.trim().to_string()) };
            let report = zone.and_then(|z| {
                crate::analytics::fetch(&token, &z, a.range_days).map(|mut r| {
                    r.zone_id = z;
                    r
                })
            });
            let _ = tx.send(Msg::Analytics(report));
        });
    }

    /// Looks at the app's own repository for new commits.
    pub fn check_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        let repo = self.store.settings.repo_path("manager");
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Update(crate::selfupdate::check(&repo)));
        });
    }

    /// Pulls, rebuilds and replaces the installed app. The window restarts when it is done.
    pub fn install_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        let repo = self.store.settings.repo_path("manager");
        let behind = self.update.as_ref().map(|u| u.behind).unwrap_or(0);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdateInstalled(crate::selfupdate::install(&repo, behind, &mut |_| {})));
        });
    }

    /// One line about the update state, for Settings.
    pub fn update_line(&self) -> String {
        if self.update_busy {
            return "Working…".into();
        }
        match &self.update {
            None => "Not checked yet.".into(),
            Some(u) => match &u.error {
                Some(e) => e.clone(),
                None if !u.has_remote => "The repository has no remote.".into(),
                None if u.behind > 0 => format!("{} new commits wait on the remote.", u.behind),
                None if u.needs_rebuild => format!("The repository is at {}, newer than this build.", u.head),
                None => "Up to date.".into(),
            },
        }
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
                Msg::Update(info) => {
                    self.update_busy = false;
                    let ready = info.available() && info.error.is_none();
                    if ready {
                        self.toast("An update is ready. Settings has the button.", false);
                    }
                    self.update = Some(info);
                    if ready && self.store.settings.update.auto_install {
                        self.install_update();
                    }
                }
                Msg::UpdateInstalled(result) => {
                    self.update_busy = false;
                    match result {
                        Ok(()) => crate::selfupdate::restart(),
                        Err(e) => self.toast(e, true),
                    }
                }
                Msg::Analytics(result) => match result {
                    Ok(report) => {
                        if self.store.settings.analytics.zone_id.is_empty() && !report.zone_id.is_empty() {
                            self.store.settings.analytics.zone_id = report.zone_id.clone();
                            self.store.settings.save();
                        }
                        self.report = report;
                    }
                    Err(e) => self.toast(format!("Analytics: {e}"), true),
                },
                Msg::Mail(result) => self.mail_done(result),
                Msg::Bar(result) => {
                    let line = match result {
                        Ok(line) => line,
                        Err(e) => format!("Problem: {e}"),
                    };
                    self.ui.insert("bar.status".into(), line.into());
                }
                Msg::Deploy(update) => {
                    let now = self.now;
                    let mut done = false;
                    if let Some(run) = self.deploy.as_mut() {
                        let was_over = run.finished.is_some();
                        run.apply(update, now);
                        done = !was_over && run.success() && !run.demo;
                    }
                    if done {
                        self.toast("The pipeline is done: the change is live.", false);
                    }
                }
                Msg::Secrets(list) => self.secrets.extend(list),
                Msg::Status(key, line) => {
                    self.ui.insert(key, line.into());
                }
                Msg::SiteBuilt(text) => {
                    self.site.building = false;
                    self.site.report = text;
                }
            }
        }
        if self.section == "settings" {
            self.sync_cfg();
        }
        let every = self.store.settings.busy_bar.sync_minutes.max(1) as f64 * 60.0;
        if self.store.settings.busy_bar.enabled && self.now - self.bar_last_sync > every && std::env::var("GLASS_SNAPSHOT").is_err() {
            self.sync_busybar(false);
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

/// Every leaf of `value` becomes a control value: text and numbers as text (a field edits
/// them), switches as true or false. A list item gets its index: "cfg.targets.0.name".
fn flatten(prefix: &str, value: &serde_json::Value, out: &mut serde_json::Map<String, serde_json::Value>) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                flatten(&format!("{prefix}.{key}"), v, out);
            }
        }
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                flatten(&format!("{prefix}.{i}"), v, out);
            }
        }
        Value::Number(n) => {
            out.insert(prefix.to_string(), n.to_string().into());
        }
        Value::String(_) | Value::Bool(_) => {
            out.insert(prefix.to_string(), value.clone());
        }
        Value::Null => {}
    }
}

/// The way back: writes the control values into `value`. A number that does not parse is
/// left as it was. True when something changed.
fn unflatten(prefix: &str, value: &mut serde_json::Value, from: &serde_json::Map<String, serde_json::Value>) -> bool {
    use serde_json::Value;
    match value {
        Value::Object(map) => map.iter_mut().fold(false, |changed, (key, v)| unflatten(&format!("{prefix}.{key}"), v, from) | changed),
        Value::Array(list) => list.iter_mut().enumerate().fold(false, |changed, (i, v)| unflatten(&format!("{prefix}.{i}"), v, from) | changed),
        Value::Null => false,
        leaf => {
            let new = match (&*leaf, from.get(prefix)) {
                (Value::String(_), Some(Value::String(s))) => Some(Value::String(s.clone())),
                (Value::Bool(_), Some(Value::Bool(b))) => Some(Value::Bool(*b)),
                (Value::Number(n), Some(Value::String(s))) => {
                    let s = s.trim();
                    if n.is_f64() { s.parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(Value::Number) } else { s.parse::<u64>().ok().map(|n| Value::Number(n.into())) }
                }
                _ => None,
            };
            match new {
                Some(new) if new != *leaf => {
                    *leaf = new;
                    true
                }
                _ => false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_go_to_the_controls_and_back() {
        let mut settings = json!({"journeyRepo": "~/a", "mail": {"port": 993, "enabled": false}, "soundVolume": 0.5, "targets": [{"name": "One"}]});
        let mut ui = serde_json::Map::new();
        flatten("cfg", &settings, &mut ui);
        assert_eq!(ui["cfg.mail.port"], "993");
        assert_eq!(ui["cfg.targets.0.name"], "One");
        assert!(!unflatten("cfg", &mut settings, &ui), "nothing was typed, so nothing changes");

        ui.insert("cfg.mail.port".into(), "143".into());
        ui.insert("cfg.mail.enabled".into(), true.into());
        ui.insert("cfg.targets.0.name".into(), "Two".into());
        ui.insert("cfg.soundVolume".into(), "loud".into());
        assert!(unflatten("cfg", &mut settings, &ui));
        assert_eq!(settings, json!({"journeyRepo": "~/a", "mail": {"port": 143, "enabled": true}, "soundVolume": 0.5, "targets": [{"name": "Two"}]}));
    }
}

//! The window: Bevy runs the app loop and draws the animated background,
//! egui (bevy_egui) draws the panels on top of it.

mod applications;
mod analytics_view;
mod deploy_view;
mod icons;
mod juice;
pub mod scene;
mod cards;
mod compose;
mod flow;
mod overview;
mod publish;
mod settings;
mod sidebar;
mod site_editor;
mod warehouse;
pub mod theme;

use crate::mail::{MailReport, MailState, Proposal};
use crate::model::{Card, Store, today};
use crate::scripting::{self, Script};
use crate::selfupdate::UpdateInfo;
use crate::shell::RepoStatus;
use crate::{busybar, mail, selfupdate, shell};
use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, Color32, LayerId, Rect, RichText, Ui, UiBuilder, pos2, vec2};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Overview,
    Applications,
    Cards,
    Compose,
    Site,
    Publish,
    Analytics,
    Flow,
    Settings,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Overview,
        Section::Applications,
        Section::Cards,
        Section::Compose,
        Section::Site,
        Section::Publish,
        Section::Analytics,
        Section::Flow,
        Section::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Section::Overview => "Overview",
            Section::Applications => "Applications",
            Section::Cards => "Fact cards",
            Section::Compose => "Compose",
            Section::Site => "Site",
            Section::Publish => "Publish",
            Section::Analytics => "Analytics",
            Section::Flow => "Data flow",
            Section::Settings => "Settings",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Section::Overview => "🏠",
            Section::Applications => "✉",
            Section::Cards => "📇",
            Section::Compose => "✨",
            Section::Site => "🌐",
            Section::Publish => "🚀",
            Section::Analytics => "📈",
            Section::Flow => "🔀",
            Section::Settings => "⚙",
        }
    }
    pub fn color(self) -> Color32 {
        match self {
            Section::Overview => theme::PINK,
            Section::Applications => theme::BLUE,
            Section::Cards => theme::VIOLET,
            Section::Compose => theme::YELLOW,
            Section::Site => theme::TEAL,
            Section::Publish => theme::GREEN,
            Section::Analytics => theme::ORANGE,
            Section::Flow => theme::TEAL,
            Section::Settings => theme::GRAY,
        }
    }
}

/// Results of background work, sent to the UI thread.
pub enum Msg {
    Toast(String, bool),
    Repos(Vec<RepoStatus>),
    ComposeDelta(String),
    ComposeDone(Result<String, String>),
    CheckDone(Result<String, String>),
    Capture(Result<Vec<Card>, String>),
    Published(String, Result<String, String>),
    Mail(Result<(MailState, Vec<Proposal>, usize), String>),
    Update(UpdateInfo),
    UpdateLog(String),
    UpdateInstalled(Result<(), String>),
    Bar(Result<String, String>),
    Models(Result<Vec<String>, String>),
    Status(String),
    Deploy(crate::deploy::Update),
    Analytics(Result<crate::analytics::Report, String>),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: f64,
}

pub struct Scripts {
    pub mail: Script,
    pub bar: Script,
}

impl Scripts {
    pub fn load(store: &Store) -> Scripts {
        let dir = store.settings.repo_path("manager").join("scripts");
        Scripts {
            mail: Script::load(&dir, "mail_rules.rn", scripting::MAIL_RULES),
            bar: Script::load(&dir, "busybar.rn", scripting::BUSYBAR),
        }
    }
}

#[derive(Resource)]
pub struct AppState {
    pub store: Store,
    pub saved_settings: crate::model::Settings,
    pub section: Section,
    pub section_since: f64,
    pub now: f64,
    pub style_ready: bool,
    tx: Sender<Msg>,
    rx: Mutex<Receiver<Msg>>,
    pub toasts: Vec<Toast>,
    pub scripts: Mutex<Scripts>,

    pub cards: cards::CardsState,
    pub apps: applications::AppsState,
    pub compose: compose::ComposeState,
    pub publish: publish::PublishState,
    pub settings_ui: settings::SettingsState,

    pub repos: Vec<RepoStatus>,
    pub repos_busy: bool,

    pub mail_state: MailState,
    pub mail_busy: bool,
    pub mail_report: Option<MailReport>,
    pub new_mail_events: usize,

    pub update: Option<UpdateInfo>,
    pub update_busy: bool,
    pub update_log: String,

    pub bar_status: String,
    pub bar_last_sync: f64,

    /// The publish being followed to the live site, if any.
    pub deploy: Option<crate::deploy::Run>,
    pub deploy_texture: Option<egui::TextureId>,
    pub deploy_labels: [Option<(f32, f32)>; 6],
    pub sfx: Vec<scene::Sfx>,
    pub juice: juice::Juice,
    /// Set to throw confetti on the next frame.
    pub confetti: bool,
    pub analytics: analytics_view::AnalyticsState,
}

impl AppState {
    fn new() -> AppState {
        let store = Store::load();
        let (tx, rx) = channel();
        let scripts = Scripts::load(&store);
        AppState {
            saved_settings: store.settings.clone(),
            section: Section::Overview,
            section_since: 0.0,
            now: 0.0,
            style_ready: false,
            tx,
            rx: Mutex::new(rx),
            toasts: vec![],
            scripts: Mutex::new(scripts),
            cards: Default::default(),
            apps: Default::default(),
            compose: compose::ComposeState::new(&store),
            publish: Default::default(),
            settings_ui: Default::default(),
            repos: vec![],
            repos_busy: false,
            mail_state: MailState::load(),
            mail_busy: false,
            mail_report: None,
            new_mail_events: 0,
            update: None,
            update_busy: false,
            update_log: String::new(),
            bar_status: String::new(),
            bar_last_sync: -1e9,
            deploy: None,
            deploy_texture: None,
            deploy_labels: [None; 6],
            sfx: vec![],
            juice: Default::default(),
            confetti: false,
            analytics: Default::default(),
            store,
        }
    }

    pub fn go(&mut self, section: Section) {
        if self.section != section {
            self.flush_drafts();
            self.section = section;
            self.section_since = self.now;
            self.sfx.push(scene::Sfx::Select);
            if section == Section::Publish || section == Section::Flow {
                self.refresh_repos();
            }
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.sfx.push(scene::Sfx::Ok);
        self.toasts.push(Toast { text: text.into(), error: false, born: self.now });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.sfx.push(scene::Sfx::Error);
        self.juice.shake();
        self.toasts.push(Toast { text: text.into(), error: true, born: self.now });
    }

    /// Runs `job` on a worker thread; it reports back through the channel.
    pub fn spawn(&self, job: impl FnOnce(Sender<Msg>) + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || job(tx));
    }

    pub fn flush_drafts(&mut self) {
        self.flush_card();
        self.flush_application();
    }

    pub fn refresh_repos(&mut self) {
        if self.repos_busy {
            return;
        }
        self.repos_busy = true;
        let paths: Vec<(String, std::path::PathBuf)> =
            crate::model::REPOS.iter().map(|k| (k.to_string(), self.store.settings.repo_path(k))).collect();
        self.spawn(move |tx| {
            let v = paths.iter().map(|(k, p)| shell::repo_status(k, p)).collect();
            let _ = tx.send(Msg::Repos(v));
        });
    }

    pub fn unpublished(&self) -> usize {
        self.repos.iter().map(|r| r.changed.len() + r.ahead as usize).sum()
    }

    // ---- mail

    pub fn check_mail(&mut self) {
        if self.mail_busy {
            return;
        }
        if !self.store.settings.mail.enabled {
            self.error("Mail check is off. Turn it on in Settings → Mail.");
            return;
        }
        self.mail_busy = true;
        let settings = self.store.settings.mail.clone();
        let mut state = self.mail_state.clone();
        let doc = self.store.applications.clone();
        let scripts_dir = self.store.settings.repo_path("manager").join("scripts");
        self.spawn(move |tx| {
            let result = mail::fetch(&settings, &mut state).map(|msgs| {
                let rules = Script::load(&scripts_dir, "mail_rules.rn", scripting::MAIL_RULES);
                let proposals = mail::analyze(&msgs, &doc, &rules);
                (state, proposals, msgs.len())
            });
            let _ = tx.send(Msg::Mail(result));
        });
    }

    fn mail_done(&mut self, result: Result<(MailState, Vec<Proposal>, usize), String>) {
        self.mail_busy = false;
        let (state, proposals, scanned) = match result {
            Ok(v) => v,
            Err(e) => {
                self.mail_report = Some(MailReport { error: Some(e.clone()), ..Default::default() });
                self.error(e);
                return;
            }
        };
        self.mail_state.uid_validity = state.uid_validity;
        self.mail_state.last_uid = state.last_uid;
        self.mail_state.last_scan = today();
        self.store.reload_applications();
        let days = self.scripts.lock().unwrap().mail.follow_up_days();
        let auto = self.store.settings.mail.auto_apply;
        let mut report = MailReport { scanned, ..Default::default() };
        for p in proposals {
            if auto && p.confident {
                if let Some(line) = mail::apply(&p, &mut self.store.applications, days) {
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
                self.error(e);
            }
        }
        self.mail_state.save();
        self.new_mail_events = report.applied.len() + report.queued;
        if self.new_mail_events > 0 {
            self.toast(format!(
                "Mail: {} new, {} applied, {} to review",
                scanned,
                report.applied.len(),
                report.queued
            ));
            self.sync_busybar(true);
        } else {
            self.toast(format!("Mail checked: {scanned} new messages, nothing to change."));
        }
        self.mail_report = Some(report);
    }

    pub fn apply_proposal(&mut self, uid: u32) {
        let Some(i) = self.mail_state.pending.iter().position(|p| p.uid == uid) else { return };
        let p = self.mail_state.pending.remove(i);
        self.flush_application();
        self.store.reload_applications();
        let days = self.scripts.lock().unwrap().mail.follow_up_days();
        match mail::apply(&p, &mut self.store.applications, days) {
            Some(line) => {
                self.mail_state.note(format!("{}  {line}", today()));
                match self.store.save_applications_as("mail") {
                    Ok(()) => self.toast(line),
                    Err(e) => self.error(e),
                }
            }
            None => self.error("This message needs a row picked by hand. Edit the application, then dismiss it."),
        }
        self.mail_state.save();
        self.sync_busybar(false);
    }

    pub fn dismiss_proposal(&mut self, uid: u32) {
        self.mail_state.pending.retain(|p| p.uid != uid);
        self.mail_state.save();
    }

    // ---- Busy Bar

    pub fn sync_busybar(&mut self, blink: bool) {
        if !self.store.settings.busy_bar.enabled {
            return;
        }
        self.bar_last_sync = self.now;
        let overdue = self.store.overdue();
        let (next_company, next_due) =
            overdue.first().map(|r| (r.company.clone(), r.due.clone())).unwrap_or_default();
        let interviews = self.store.applications.rows.iter().filter(|r| r.stage == "interview").count();
        let headline = self.scripts.lock().unwrap().bar.headline(
            overdue.len() as i64,
            self.store.active().len() as i64,
            interviews as i64,
            &next_company,
            &next_due,
            self.new_mail_events as i64,
        );
        let (top, bottom, color) = match headline {
            Ok(v) => v,
            Err(e) => {
                self.bar_status = format!("busybar.rn: {e}");
                return;
            }
        };
        let s = self.store.settings.busy_bar.clone();
        let blink = blink && s.blink_on_mail;
        self.spawn(move |tx| {
            let r = busybar::draw(&s, &top, &bottom, &color, blink).map(|_| format!("Shown: {top} / {bottom}"));
            let _ = tx.send(Msg::Bar(r));
        });
    }

    // ---- updates

    pub fn check_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        let repo = self.store.settings.repo_path("manager");
        self.spawn(move |tx| {
            let _ = tx.send(Msg::Update(selfupdate::check(&repo)));
        });
    }

    pub fn install_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_log.clear();
        let repo = self.store.settings.repo_path("manager");
        let behind = self.update.as_ref().map(|u| u.behind).unwrap_or(0);
        self.spawn(move |tx| {
            let log_tx = tx.clone();
            let r = selfupdate::install(&repo, behind, &mut |line| {
                let _ = log_tx.send(Msg::UpdateLog(line.to_string()));
            });
            let _ = tx.send(Msg::UpdateInstalled(r));
        });
    }

    fn startup(&mut self) {
        self.refresh_repos();
        if self.store.settings.update.check_on_start {
            self.check_update();
        }
        if self.store.settings.mail.enabled && self.store.settings.mail.check_on_start {
            self.check_mail();
        }
        self.sync_busybar(false);
    }

    fn poll(&mut self) {
        let msgs: Vec<Msg> = self.rx.lock().unwrap().try_iter().collect();
        for msg in msgs {
            match msg {
                Msg::Toast(t, error) => {
                    if error {
                        self.error(t)
                    } else {
                        self.toast(t)
                    }
                }
                Msg::Repos(v) => {
                    self.repos = v;
                    self.repos_busy = false;
                    self.publish_sync_selection();
                }
                Msg::ComposeDelta(t) => self.compose.output = t,
                Msg::ComposeDone(r) => self.compose_done(r),
                Msg::CheckDone(r) => self.check_done(r),
                Msg::Capture(r) => self.capture_done(r),
                Msg::Published(kind, r) => self.published(kind, r),
                Msg::Deploy(u) => {
                    let now = self.now;
                    if let Some(run) = self.deploy.as_mut() {
                        let was_over = run.finished.is_some();
                        run.apply(u, now);
                        if !was_over && run.success() && !run.demo {
                            self.toast("The pipeline is done.");
                        }
                    }
                }
                Msg::Analytics(r) => self.analytics_done(r),
                Msg::Mail(r) => self.mail_done(r),
                Msg::Update(info) => {
                    self.update_busy = false;
                    let auto = self.store.settings.update.auto_install && info.available() && info.error.is_none();
                    if info.behind > 0 {
                        self.toast(format!("Update available: {} new commits.", info.behind));
                    }
                    self.update = Some(info);
                    if auto {
                        self.install_update();
                    }
                }
                Msg::UpdateLog(line) => {
                    if !line.is_empty() {
                        self.update_log.push_str(&line);
                        self.update_log.push('\n');
                    }
                }
                Msg::UpdateInstalled(r) => {
                    self.update_busy = false;
                    match r {
                        Ok(()) => {
                            self.flush_drafts();
                            selfupdate::restart();
                        }
                        Err(e) => self.error(e),
                    }
                }
                Msg::Bar(r) => {
                    self.bar_status = match r {
                        Ok(s) => s,
                        Err(e) => e,
                    }
                }
                Msg::Models(r) => self.models_loaded(r),
                Msg::Status(s) => self.settings_ui.status = s,
            }
        }
        // Settings are saved as soon as they change.
        if self.store.settings != self.saved_settings {
            self.store.settings.save();
            self.saved_settings = self.store.settings.clone();
        }
        self.autosave_drafts();
        let every = self.store.settings.busy_bar.sync_minutes.max(1) as f64 * 60.0;
        if self.store.settings.busy_bar.enabled && self.now - self.bar_last_sync > every {
            self.sync_busybar(false);
        }
    }
}

// ---- Bevy app

#[derive(Resource)]
struct Snapshot {
    dir: String,
    frame: u32,
}

pub fn run() {
    let state = AppState::new();
    let animations = state.store.settings.animations;
    let mut app = App::new();
    app.insert_resource(ClearColor(if std::env::var("VSM_CLEAR").is_ok() { Color::srgb_u8(200, 30, 30) } else { Color::srgb_u8(8, 10, 26) }))
        .add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).set(WindowPlugin {
            primary_window: Some(Window {
                title: "vchudaev Dashboard".into(),
                resolution: bevy::window::WindowResolution::new(1380, 880),
                resize_constraints: bevy::window::WindowResizeConstraints {
                    min_width: 1080.0,
                    min_height: 680.0,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .insert_resource(state)
        .add_systems(Startup, (scene::setup, warehouse::setup, scene::setup_sfx, start_jobs).chain())
        .add_systems(Update, (scene::animate_backdrop, warehouse::animate.run_if(resource_exists::<warehouse::Warehouse>), scene::play_sfx))
        .add_systems(EguiPrimaryContextPass, ui_system);
    // Draw every frame while the window has focus, rest when it does not.
    app.insert_resource(bevy::winit::WinitSettings {
        focused_mode: if animations {
            bevy::winit::UpdateMode::Continuous
        } else {
            bevy::winit::UpdateMode::reactive(std::time::Duration::from_millis(250))
        },
        unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(std::time::Duration::from_secs(2)),
    });
    if let Ok(dir) = std::env::var("VSM_SNAPSHOT") {
        app.insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::Continuous,
        });
        let _ = std::fs::create_dir_all(&dir);
        app.insert_resource(Snapshot { dir, frame: 0 }).add_systems(Update, snapshot_system);
    }
    app.run();
}

fn start_jobs(mut state: ResMut<AppState>, snapshot: Option<Res<Snapshot>>) {
    if snapshot.is_none() {
        state.startup();
    } else {
        state.refresh_repos();
    }
}

/// Debug helper: VSM_SNAPSHOT=<dir> saves a PNG of every section, then quits.
fn snapshot_system(mut commands: Commands, mut snap: ResMut<Snapshot>, mut state: ResMut<AppState>, time: Res<Time>) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    const SETTLE: f32 = 2.5;
    let t = time.elapsed_secs() - 1.5;
    if t < 0.0 {
        return;
    }
    if std::env::var("VSM_SNAPSHOT_DEPLOY").is_ok() {
        // Pictures of the deploy animation, taken along the demo run.
        if snap.frame == 0 {
            snap.frame = 1;
            state.go(Section::Publish);
            state.start_deploy_demo();
        }
        let shots = [2.0, 5.0, 8.5, 12.0, 14.5, 17.0];
        let n = snap.frame as usize - 1;
        if n < shots.len() && t > shots[n] {
            snap.frame += 1;
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("{}/deploy-{}.png", snap.dir, n + 1)));
        } else if n >= shots.len() && t > 18.5 {
            std::process::exit(0);
        }
        return;
    }
    let index = (t / SETTLE) as usize;
    // frame: 2 * index = section opened, 2 * index + 1 = picture taken
    if index >= Section::ALL.len() {
        if t > SETTLE * Section::ALL.len() as f32 + 1.0 {
            std::process::exit(0);
        }
        return;
    }
    let section = Section::ALL[index];
    if snap.frame == 2 * index as u32 {
        snap.frame += 1;
        state.go(section);
        if section == Section::Applications {
            state.apps.selected = state.store.applications.rows.last().map(|r| r.number);
        }
        if section == Section::Cards {
            state.cards.selected = state.store.cards.first().map(|c| c.id.clone());
        }
        if let Ok(tab) = std::env::var("VSM_SNAPSHOT_TAB") {
            state.settings_ui.tab = match tab.as_str() {
                "ai" => settings::Tab::Ai,
                "mail" => settings::Tab::Mail,
                "bar" => settings::Tab::BusyBar,
                "mcp" => settings::Tab::Mcp,
                "updates" => settings::Tab::Updates,
                "scripts" => settings::Tab::Scripts,
                "targets" => settings::Tab::Targets,
                _ => settings::Tab::General,
            };
        }
    }
    if snap.frame == 2 * index as u32 + 1 && t - index as f32 * SETTLE > SETTLE - 0.5 {
        snap.frame += 1;
        let path = format!("{}/{}-{}.png", snap.dir, index + 1, section.label().to_lowercase().replace(' ', "-"));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

fn ui_system(mut contexts: EguiContexts, mut state: ResMut<AppState>, time: Res<Time>) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let state = &mut *state;
    if !state.style_ready {
        // New fonts take effect on the next pass, so nothing is drawn in this one.
        theme::setup(&ctx);
        state.style_ready = true;
        ctx.request_repaint();
        return Ok(());
    }
    state.now = time.elapsed_secs_f64();
    state.poll();

    let dt = time.delta_secs().min(0.05);
    let juicy = state.store.settings.animations;
    // Every click gets a spark and a blip.
    if let Some(at) = ctx.input(|i| i.pointer.primary_clicked().then(|| i.pointer.interact_pos()).flatten()) {
        if juicy {
            state.juice.sparks(at, state.section.color());
        }
        if state.sfx.is_empty() {
            state.sfx.push(scene::Sfx::Click);
        }
    }
    let shake = if juicy { state.juice.offset(state.now, dt) } else { egui::Vec2::ZERO };
    let screen = ctx.content_rect().translate(shake);
    let mut root = Ui::new(ctx.clone(), "root".into(), UiBuilder::new().layer_id(LayerId::background()).max_rect(screen));
    let side_w = 236.0;
    let side = Rect::from_min_max(screen.min, pos2(screen.left() + side_w, screen.bottom())).shrink(12.0);
    let main = Rect::from_min_max(pos2(screen.left() + side_w, screen.top()), screen.max)
        .shrink2(vec2(0.0, 12.0))
        .translate(vec2(-2.0, 0.0));
    let main = Rect::from_min_max(main.min, pos2(main.right() - 10.0, main.bottom()));

    root.scope_builder(UiBuilder::new().max_rect(side), |ui| sidebar::show(ui, state));

    // Each section slides in a little when it opens.
    let t = theme::ease_out(((state.now - state.section_since) / 0.28) as f32);
    let animated = if state.store.settings.animations { t } else { 1.0 };
    let main = main.translate(vec2(0.0, (1.0 - animated) * 14.0));
    root.scope_builder(UiBuilder::new().max_rect(main), |ui| {
        ui.set_clip_rect(main.expand(6.0));
        ui.multiply_opacity(0.25 + 0.75 * animated);
        update_banner(ui, state);
        match state.section {
            Section::Overview => overview::show(ui, state),
            Section::Applications => applications::show(ui, state),
            Section::Cards => cards::show(ui, state),
            Section::Compose => compose::show(ui, state),
            Section::Site => site_editor::show(ui, state),
            Section::Publish => publish::show(ui, state),
            Section::Analytics => analytics_view::show(ui, state),
            Section::Flow => flow::show(ui, state),
            Section::Settings => settings::show(ui, state),
        }
    });
    deploy_view::show(&ctx, state);
    toasts(&ctx, state);
    if state.confetti {
        state.confetti = false;
        if juicy {
            state.juice.confetti(ctx.content_rect());
        }
    }
    state.juice.paint(&ctx, dt);
    Ok(())
}

/// Shown on every section when new commits wait in the app repo.
fn update_banner(ui: &mut Ui, state: &mut AppState) {
    let Some(info) = state.update.clone().filter(|u| u.available()) else { return };
    theme::glass_tinted(theme::GREEN).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.horizontal(|ui| {
            theme::icon_badge(ui, "⬆", theme::GREEN, 26.0);
            let text = if info.behind > 0 {
                format!("A new version is ready: {} new commit{} in the app repo.", info.behind, if info.behind == 1 { "" } else { "s" })
            } else {
                "The app repo is newer than this build. Rebuild to get the changes.".to_string()
            };
            ui.label(RichText::new(text).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if state.update_busy {
                    theme::spinner(ui, theme::GREEN);
                    ui.label(RichText::new("Updating… the app restarts when the build is done").color(theme::MUTED));
                } else {
                    if theme::cta(ui, "Update and restart", theme::GREEN, theme::TEAL).clicked() {
                        state.install_update();
                    }
                    if ui.button("Details").clicked() {
                        state.settings_ui.tab = settings::Tab::Updates;
                        state.go(Section::Settings);
                    }
                }
            });
        });
    });
    ui.add_space(6.0);
}

fn toasts(ctx: &egui::Context, state: &mut AppState) {
    let now = state.now;
    state.toasts.retain(|t| now - t.born < if t.error { 9.0 } else { 4.5 });
    let mut dismiss = None;
    for (i, t) in state.toasts.iter().rev().take(4).enumerate() {
        let age = (now - t.born) as f32;
        let life = if t.error { 9.0 } else { 4.5 };
        let k = theme::ease_out(age / 0.25) * theme::ease_out((life - age) / 0.4);
        let color = if t.error { theme::RED } else { theme::GREEN };
        egui::Area::new(egui::Id::new(("toast", t.born.to_bits())))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0 + (1.0 - k) * 60.0, -20.0 - i as f32 * 58.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                let r = theme::glass_tinted(color).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if t.error { "⚠" } else { "✔" }).color(color).size(16.5));
                        ui.add(egui::Label::new(RichText::new(&t.text).size(11.0)).wrap());
                    });
                });
                if r.response.interact(egui::Sense::click()).clicked() {
                    dismiss = Some(t.born);
                }
            });
    }
    if let Some(born) = dismiss {
        state.toasts.retain(|t| t.born != born);
    }
}

/// A labeled single-line text field.
pub fn field(ui: &mut Ui, label: &str, value: &mut String) -> egui::Response {
    ui.vertical(|ui| {
        theme::caption(ui, label);
        ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)))
    })
    .inner
}

pub fn file_sets(map: &BTreeMap<String, BTreeSet<String>>, kind: &str) -> BTreeSet<String> {
    map.get(kind).cloned().unwrap_or_default()
}

/// Splits a rectangle into columns by weight.
pub fn split(rect: Rect, weights: &[f32], gap: f32) -> Vec<Rect> {
    let total: f32 = weights.iter().sum();
    let usable = rect.width() - gap * (weights.len() as f32 - 1.0);
    let mut x = rect.left();
    weights
        .iter()
        .map(|w| {
            let width = usable * w / total;
            let r = Rect::from_min_max(pos2(x, rect.top()), pos2(x + width, rect.bottom()));
            x += width + gap;
            r
        })
        .collect()
}

/// Runs `add` inside `rect`.
pub fn pane<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add).inner
}

/// Section title with actions on the right.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            theme::title(ui, title);
            theme::subtitle(ui, subtitle);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
    ui.add_space(8.0);
}

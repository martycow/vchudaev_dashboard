use super::theme::{self, alpha};
use super::{AppState, Msg, Scripts, field, page_header, pane};
use crate::model::settings::{ComposeTarget, REPOS, Settings, default_targets, repo_blurb, repo_label};
use crate::{ai, busybar, keychain, mail, mcp, selfupdate, shell};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, Ui, vec2};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    General,
    Ai,
    Targets,
    Mail,
    BusyBar,
    Mcp,
    Updates,
    Analytics,
    Scripts,
}

impl Tab {
    const ALL: [Tab; 9] = [Tab::General, Tab::Ai, Tab::Targets, Tab::Mail, Tab::BusyBar, Tab::Mcp, Tab::Analytics, Tab::Updates, Tab::Scripts];
    fn label(self) -> (&'static str, &'static str, Color32) {
        match self {
            Tab::General => ("📁", "General", theme::BLUE),
            Tab::Ai => ("💡", "AI engine", theme::YELLOW),
            Tab::Targets => ("🎯", "Compose targets", theme::PINK),
            Tab::Mail => ("✉", "Mail", theme::TEAL),
            Tab::BusyBar => ("📟", "Busy Bar", theme::ORANGE),
            Tab::Mcp => ("🔌", "MCP server", theme::VIOLET),
            Tab::Updates => ("⬆", "Updates", theme::GREEN),
            Tab::Analytics => ("📈", "Analytics", theme::ORANGE),
            Tab::Scripts => ("📜", "Rune scripts", theme::RED),
        }
    }
}

#[derive(Default)]
pub struct SettingsState {
    pub tab: Tab,
    pub status: String,
    /// Secrets typed but not saved yet, by Keychain account.
    secrets: BTreeMap<String, String>,
    /// Which Keychain accounts hold a value (read once, then kept in step).
    stored: BTreeMap<String, bool>,
    models: BTreeMap<String, Vec<String>>,
    models_for: String,
    busy: bool,
    target: usize,
}

impl AppState {
    pub fn models_loaded(&mut self, r: Result<Vec<String>, String>) {
        self.settings_ui.busy = false;
        match r {
            Ok(list) => {
                self.settings_ui.status = format!("{} models found.", list.len());
                let key = self.settings_ui.models_for.clone();
                self.settings_ui.models.insert(key, list);
            }
            Err(e) => self.settings_ui.status = e,
        }
    }

    /// Runs a slow settings action; its one-line result lands in the status bar.
    fn settings_job(&mut self, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
        self.settings_ui.status = "Working…".into();
        self.spawn(move |tx| {
            let text = match job() {
                Ok(s) => format!("✔ {s}"),
                Err(e) => format!("⚠ {e}"),
            };
            let _ = tx.send(Msg::Status(text));
        });
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    page_header(ui, "Settings", "Saved as you type. Secrets live in the macOS Keychain, never in files.", |ui| {
        ui.label(RichText::new(format!("v{} · {}", selfupdate::VERSION, selfupdate::BUILD_HASH)).monospace().size(11.0).color(theme::FAINT));
    });
    let rest = ui.available_rect_before_wrap();
    let nav_w = 210.0;
    let nav = egui::Rect::from_min_max(rest.min, egui::pos2(rest.left() + nav_w, rest.bottom()));
    let body = egui::Rect::from_min_max(egui::pos2(rest.left() + nav_w + 10.0, rest.top()), rest.max);
    pane(ui, nav, |ui| {
        theme::glass().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            for tab in Tab::ALL {
                let (icon, label, color) = tab.label();
                let selected = state.settings_ui.tab == tab;
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || selected, 0.14);
                let p = ui.painter();
                if selected {
                    p.rect_filled(rect, 0.0, alpha(color, 0.22));
                    p.rect_filled(egui::Rect::from_min_size(rect.min + vec2(0.0, 9.0), vec2(3.5, 22.0)), 0.0, color);
                } else {
                    p.rect_filled(rect, 0.0, alpha(Color32::WHITE, 0.05 * hover));
                }
                theme::paint_badge(p, egui::Rect::from_center_size(egui::pos2(rect.left() + 24.0 + 2.0 * hover, rect.center().y), vec2(26.0, 26.0)), icon, color);
                p.text(egui::pos2(rect.left() + 46.0 + 2.0 * hover, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.0), if selected { Color32::WHITE } else { theme::TEXT });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    state.settings_ui.tab = tab;
                    state.settings_ui.status.clear();
                }
            }
        });
    });
    pane(ui, body, |ui| {
        theme::glass().show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            let status_h = if state.settings_ui.status.is_empty() { 0.0 } else { 44.0 };
            ScrollArea::vertical().id_salt("settings").auto_shrink(false).max_height(ui.available_height() - status_h).show(ui, |ui| {
                ui.set_max_width(760.0_f32.min(ui.available_width()));
                match state.settings_ui.tab {
                    Tab::General => general(ui, state),
                    Tab::Analytics => analytics_tab(ui, state),
                    Tab::Ai => ai_tab(ui, state),
                    Tab::Targets => targets(ui, state),
                    Tab::Mail => mail_tab(ui, state),
                    Tab::BusyBar => bar_tab(ui, state),
                    Tab::Mcp => mcp_tab(ui, state),
                    Tab::Updates => updates(ui, state),
                    Tab::Scripts => scripts(ui, state),
                }
            });
            if !state.settings_ui.status.is_empty() {
                let s = state.settings_ui.status.clone();
                let color = if s.starts_with('⚠') { theme::ORANGE } else if s.starts_with('✔') { theme::GREEN } else { theme::MUTED };
                theme::inset().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(s).size(11.0).color(color)).truncate());
                });
            }
        });
    });
}

fn group(ui: &mut Ui, title: &str, hint: &str) {
    ui.add_space(6.0);
    theme::heading(ui, title);
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(11.0).color(theme::MUTED));
    }
    ui.add_space(2.0);
}

/// A password field bound to one Keychain account.
fn secret(ui: &mut Ui, state: &mut AppState, account: &str, label: &str, hint: &str) {
    let stored = *state.settings_ui.stored.entry(account.to_string()).or_insert_with(|| keychain::has(account));
    theme::caption(ui, label);
    ui.horizontal(|ui| {
        let buf = state.settings_ui.secrets.entry(account.to_string()).or_default();
        ui.add(
            egui::TextEdit::singleline(buf)
                .password(true)
                .hint_text(if stored { "saved in Keychain · type to replace" } else { hint })
                .desired_width((ui.available_width() - 250.0).max(120.0))
                .margin(vec2(8.0, 6.0)),
        );
        let typed = !buf.trim().is_empty();
        if ui.add_enabled(typed, egui::Button::new("Save to Keychain")).clicked() {
            let value = buf.trim().to_string();
            buf.clear();
            match keychain::set(account, &value) {
                Ok(()) => {
                    state.settings_ui.stored.insert(account.to_string(), true);
                    state.settings_ui.status = format!("✔ {label} is saved in the Keychain.");
                }
                Err(e) => state.settings_ui.status = format!("⚠ {e}"),
            }
        }
        theme::pill(ui, if stored { "saved" } else { "empty" }, if stored { theme::GREEN } else { theme::GRAY });
    });
}

fn general(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Repositories", "The four folders of the portfolio. A path can start with ~/.");
    for kind in REPOS {
        let s = &mut state.store.settings;
        let value = match kind {
            "journey" => &mut s.journey_repo,
            "resume" => &mut s.resume_repo,
            "site" => &mut s.site_repo,
            _ => &mut s.manager_repo,
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(theme::repo_color(kind)));
            ui.label(RichText::new(repo_label(kind)).strong());
            ui.label(RichText::new(repo_blurb(kind)).size(11.0).color(theme::MUTED));
        });
        let before = value.clone();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width() - 90.0).font(egui::TextStyle::Monospace).margin(vec2(8.0, 6.0)));
            let ok = crate::model::settings::expand(value).join(".git").exists();
            theme::pill(ui, if ok { "git ✓" } else { "not found" }, if ok { theme::GREEN } else { theme::RED });
        });
        if *value != before && kind == "journey" {
            state.store.reload_cards();
            state.store.reload_applications();
        }
    }
    group(ui, "Files", "Paths inside the Journey repo.");
    ui.columns(2, |c| {
        field(&mut c[0], "Fact cards folder", &mut state.store.settings.facts_subpath);
        field(&mut c[1], "Applications file", &mut state.store.settings.applications_subpath);
    });
    field(ui, "resume-gen folder (generate.mjs: Markdown to PDF and DOCX)", &mut state.store.settings.resume_gen_dir);
    ui.horizontal(|ui| {
        if ui.button("Reload cards and applications").clicked() {
            state.store.reload_cards();
            state.store.reload_applications();
            state.refresh_repos();
            state.toast(format!("{} cards, {} applications.", state.store.cards.len(), state.store.applications.rows.len()));
        }
        if ui.button("Open the settings file in Finder").clicked() {
            let _ = shell::run("open", &["-R", &Settings::file().to_string_lossy()], None, None);
        }
    });
    group(ui, "Look", "");
    theme::toggle(ui, &mut state.store.settings.animations, "Animations (moving backdrop, sparks, confetti, screen shake). Applies in full after a restart.");
    group(ui, "Sound", "Chip-tune effects, made by the app itself: clicks, section changes, deploy stages.");
    theme::toggle(ui, &mut state.store.settings.sound, "Sound effects");
    ui.horizontal(|ui| {
        ui.label("Volume");
        ui.add(egui::Slider::new(&mut state.store.settings.sound_volume, 0.0..=1.0).show_value(false));
        if ui.button("Test").clicked() {
            state.sfx.push(crate::ui::scene::Sfx::Fanfare);
        }
    });
}

fn analytics_tab(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Cloudflare", "The site is served through Cloudflare, which counts every request. The app reads those counts; the site gets no tracker and no cookies.");
    theme::toggle(ui, &mut state.store.settings.analytics.enabled, "Load analytics when the Analytics section opens");
    let before = state.settings_ui.stored.get(crate::analytics::TOKEN_ACCOUNT).copied();
    secret(ui, state, crate::analytics::TOKEN_ACCOUNT, "API token (read only)", "Cloudflare API token");
    if state.settings_ui.stored.get(crate::analytics::TOKEN_ACCOUNT).copied() != before {
        state.analytics_token_changed();
    }
    ui.label(RichText::new("Create it at dash.cloudflare.com: My Profile, API Tokens, Create Token, Create Custom Token. Permissions: Zone / Zone / Read and Zone / Analytics / Read, for the zone vchudaev.dev only.").size(11.0).color(theme::MUTED));
    ui.columns(2, |c| {
        field(&mut c[0], "Domain", &mut state.store.settings.analytics.domain);
        field(&mut c[1], "Zone id (found by itself when empty)", &mut state.store.settings.analytics.zone_id);
    });
    ui.horizontal(|ui| {
        if state.analytics.busy {
            theme::spinner(ui, theme::ORANGE);
        } else if ui.button("Test the connection").clicked() {
            state.analytics.error.clear();
            state.analytics_token_changed();
            state.refresh_analytics();
        }
        if !state.analytics.error.is_empty() {
            ui.label(RichText::new(&state.analytics.error).color(theme::RED));
        } else if !state.analytics.report.fetched_at.is_empty() && !state.analytics.sample {
            theme::pill(ui, &format!("ok · {}", state.analytics.report.fetched_at), theme::GREEN);
        }
    });
    group(ui, "Click counter", "Counts clicks on links and pictures of the site.");
    let site = state.store.settings.repo_path("site");
    let beacon = site.join("public/t.js").exists();
    let branch = site.join(".git/refs/heads/claude/click-beacon").exists();
    ui.horizontal(|ui| {
        let (text, color) = if beacon {
            ("beacon is in the site repo", theme::GREEN)
        } else if branch {
            ("beacon is ready on the branch claude/click-beacon, not merged yet", theme::YELLOW)
        } else {
            ("beacon is not in the site repo", theme::ORANGE)
        };
        theme::pill(ui, text, color);
    });
    ui.label(RichText::new("How it works: a 1 KB first-party script (public/t.js, allowed by the strict CSP) sends navigator.sendBeacon to /e/c/<label> on a click. nginx answers 204. Cloudflare counts that request, and the Analytics section reads it as a click. No third party sees anything.").size(11.0).color(theme::MUTED));
    ui.label(RichText::new("To switch it on: merge the branch into main and push, then reload nginx on the Raspberry Pi once (deploy/nginx/portfolio.conf has a new location /e/).").size(11.0).color(theme::MUTED));
}

fn ai_tab(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Engine", "Compose, fact check, card capture and cover letters all use this engine.");
    for (id, name) in ai::PROVIDERS {
        let selected = state.store.settings.provider == id;
        let note = match id {
            "claudeAPI" => "Streaming, adaptive thinking. Needs an Anthropic API key.",
            "openAIAPI" => "Responses API. Needs an OpenAI API key.",
            _ => "Runs `claude -p` with your Claude subscription. No key needed.",
        };
        let frame = if selected { theme::glass_tinted(theme::YELLOW) } else { theme::inset() };
        let r = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").size(16.5).color(if selected { theme::YELLOW } else { theme::FAINT }));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name).strong());
                        ui.label(RichText::new(note).size(11.0).color(theme::MUTED));
                    });
                });
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() {
            state.store.settings.provider = id.to_string();
        }
    }
    let provider = state.store.settings.provider.clone();
    match provider.as_str() {
        "claudeAPI" => {
            group(ui, "Claude API", "");
            secret(ui, state, keychain::ANTHROPIC, "Anthropic API key", "sk-ant-…");
            model_row(ui, state, "claudeAPI");
            theme::caption(ui, "Effort");
            ui.horizontal(|ui| {
                for e in ["low", "medium", "high", "xhigh", "max"] {
                    if theme::chip(ui, e, state.store.settings.claude_effort == e, theme::YELLOW).clicked() {
                        state.store.settings.claude_effort = e.into();
                    }
                }
            });
        }
        "openAIAPI" => {
            group(ui, "OpenAI API", "");
            secret(ui, state, keychain::OPENAI, "OpenAI API key", "sk-…");
            model_row(ui, state, "openAIAPI");
        }
        _ => {
            group(ui, "Claude Code CLI", "");
            let found = shell::which("claude");
            ui.horizontal(|ui| {
                theme::pill(ui, if found.is_some() { "claude found" } else { "claude not found" }, if found.is_some() { theme::GREEN } else { theme::RED });
                ui.label(RichText::new(found.unwrap_or_default()).monospace().size(11.0).color(theme::MUTED));
            });
            field(ui, "Model (alias or id)", &mut state.store.settings.cli_model);
        }
    }
    group(ui, "Style guide", "Sent with every request.");
    ui.add(egui::TextEdit::multiline(&mut state.store.settings.style_guide).desired_width(f32::INFINITY).desired_rows(6).margin(vec2(8.0, 6.0)));
    if ui.small_button("Reset to the default").clicked() {
        state.store.settings.style_guide = crate::model::settings::STYLE_GUIDE.into();
    }
}

fn model_row(ui: &mut Ui, state: &mut AppState, provider: &'static str) {
    theme::caption(ui, "Model");
    ui.horizontal(|ui| {
        let value = if provider == "claudeAPI" { &mut state.store.settings.claude_model } else { &mut state.store.settings.openai_model };
        ui.add(egui::TextEdit::singleline(value).desired_width(260.0).font(egui::TextStyle::Monospace).margin(vec2(8.0, 6.0)));
        if let Some(list) = state.settings_ui.models.get(provider) {
            egui::ComboBox::from_id_salt(("models", provider)).selected_text("pick").show_ui(ui, |ui| {
                for m in list {
                    if ui.selectable_label(value == m, m).clicked() {
                        *value = m.clone();
                    }
                }
            });
        }
        if state.settings_ui.busy {
            theme::spinner(ui, theme::YELLOW);
        } else if ui.button("Load the list").clicked() {
            state.settings_ui.busy = true;
            state.settings_ui.models_for = provider.into();
            state.spawn(move |tx| {
                let _ = tx.send(Msg::Models(ai::list_models(provider)));
            });
        }
    });
}

fn targets(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Compose targets", "A target is one file the AI can write, with its own instructions.");
    let n = state.store.settings.targets.len();
    state.settings_ui.target = state.settings_ui.target.min(n.saturating_sub(1));
    ui.horizontal_wrapped(|ui| {
        for (i, t) in state.store.settings.targets.iter().enumerate() {
            if theme::chip(ui, &t.name, state.settings_ui.target == i, theme::repo_color(&t.repo)).clicked() {
                state.settings_ui.target = i;
            }
        }
        if ui.button("＋ New").clicked() {
            state.store.settings.targets.push(ComposeTarget {
                id: format!("target-{}", n + 1),
                name: "New target".into(),
                repo: "journey".into(),
                path: "New.md".into(),
                include_private: false,
                instructions: String::new(),
            });
            state.settings_ui.target = n;
        }
    });
    let i = state.settings_ui.target;
    let mut delete = false;
    if let Some(t) = state.store.settings.targets.get_mut(i) {
        ui.columns(2, |c| {
            field(&mut c[0], "Name", &mut t.name);
            field(&mut c[1], "Id (used by MCP)", &mut t.id);
        });
        theme::caption(ui, "Repository");
        ui.horizontal(|ui| {
            for kind in REPOS {
                if theme::chip(ui, repo_label(kind), t.repo == kind, theme::repo_color(kind)).clicked() {
                    t.repo = kind.into();
                }
            }
        });
        field(ui, "File path inside the repo", &mut t.path);
        theme::toggle(ui, &mut t.include_private, "Private cards go into the prompt by default");
        theme::caption(ui, "Instructions for the AI");
        ui.add(egui::TextEdit::multiline(&mut t.instructions).desired_width(f32::INFINITY).desired_rows(9).margin(vec2(8.0, 6.0)));
        ui.horizontal(|ui| {
            if ui.button("Delete this target").clicked() {
                delete = true;
            }
            if ui.button("Restore the default set").clicked() {
                state.settings_ui.status = "✔ Default targets restored.".into();
                state.store.settings.targets = default_targets();
            }
        });
    }
    if delete && i < state.store.settings.targets.len() {
        state.store.settings.targets.remove(i);
    }
}

fn mail_tab(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Mailbox", "The app reads new mail over IMAP when it starts and updates Applications. It never sends, moves or marks anything.");
    theme::toggle(ui, &mut state.store.settings.mail.enabled, "Check mail");
    theme::toggle(ui, &mut state.store.settings.mail.check_on_start, "Check when the app starts");
    let m = &mut state.store.settings.mail;
    ui.columns(2, |c| {
        field(&mut c[0], "IMAP host", &mut m.host);
        let mut port = m.port.to_string();
        if field(&mut c[1], "Port", &mut port).changed() {
            m.port = port.trim().parse().unwrap_or(993);
        }
    });
    ui.columns(2, |c| {
        field(&mut c[0], "Account (login email)", &mut m.user);
        field(&mut c[1], "Mailbox", &mut m.mailbox);
    });
    field(ui, "Only mail sent to this address (empty = all mail)", &mut m.recipient);
    secret(ui, state, keychain::IMAP, "App password", "16 letters from Google");
    theme::inset().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("vchudaev.dev mail runs on Google Workspace. Google wants an app password for IMAP:").size(11.0).color(theme::MUTED));
        ui.label(RichText::new("1. Turn on 2-Step Verification for the account.\n2. Open myaccount.google.com/apppasswords and make a password named \"Dashboard\".\n3. Paste it above and press Save to Keychain.").size(11.0));
    });
    let m = &mut state.store.settings.mail;
    group(ui, "What to do with new mail", "");
    theme::toggle(ui, &mut m.auto_apply, "Apply clear stage changes without asking (rejections, interviews, offers for a known company)");
    ui.horizontal(|ui| {
        ui.label("First scan looks back");
        ui.add(egui::DragValue::new(&mut m.lookback_days).range(1..=180).suffix(" days"));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let settings = state.store.settings.mail.clone();
        if ui.button("Test the connection").clicked() {
            state.settings_job(move || mail::test_connection(&settings));
        }
        if state.mail_busy {
            theme::spinner(ui, theme::TEAL);
            ui.label("Reading mail…");
        } else if theme::cta(ui, "Check mail now", theme::TEAL, theme::BLUE).clicked() {
            state.check_mail();
        }
        if ui.button("Forget what was read").on_hover_text("The next check scans the look-back window again.").clicked() {
            state.mail_state.last_uid = 0;
            state.mail_state.uid_validity = 0;
            state.mail_state.save();
            state.settings_ui.status = "✔ The next check starts from scratch.".into();
        }
    });
    if let Some(r) = &state.mail_report {
        let text = match &r.error {
            Some(e) => format!("Last check failed: {e}"),
            None => format!("Last check: {} new messages, {} applied, {} waiting for review.", r.scanned, r.applied.len(), r.queued),
        };
        ui.label(RichText::new(text).size(11.0).color(if r.error.is_some() { theme::ORANGE } else { theme::MUTED }));
    }
    if !state.mail_state.history.is_empty() {
        group(ui, "History", "");
        theme::inset().show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in state.mail_state.history.iter().rev().take(12) {
                ui.label(RichText::new(line).monospace().size(11.0));
            }
        });
    }
}

fn bar_tab(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Busy Bar", "Shows the job hunt on the Busy Bar display: overdue follow-ups, active applications, new mail. The text comes from scripts/busybar.rn.");
    theme::toggle(ui, &mut state.store.settings.busy_bar.enabled, "Sync with Busy Bar");
    let b = &mut state.store.settings.busy_bar;
    theme::caption(ui, "Connection");
    ui.horizontal(|ui| {
        for (id, label) in [("usb", "USB"), ("wifi", "Wi-Fi"), ("cloud", "Busy Cloud")] {
            if theme::chip(ui, label, b.connection == id, theme::ORANGE).clicked() {
                b.connection = id.into();
            }
        }
    });
    let connection = b.connection.clone();
    match connection.as_str() {
        "usb" => {
            ui.label(RichText::new("Plug the device in with USB. It answers at http://10.0.4.20 and needs no password.").size(11.0).color(theme::MUTED));
        }
        "wifi" => {
            field(ui, "Device address (IP or name.local)", &mut b.host);
            secret(ui, state, keychain::BUSYBAR, "HTTP API password", "set on the device");
        }
        _ => {
            ui.label(RichText::new("Works from anywhere. Make a token at cloud.busy.app.").size(11.0).color(theme::MUTED));
            secret(ui, state, keychain::BUSYBAR, "Cloud API token", "token from cloud.busy.app");
        }
    }
    let b = &mut state.store.settings.busy_bar;
    ui.horizontal(|ui| {
        ui.label("Refresh every");
        ui.add(egui::DragValue::new(&mut b.sync_minutes).range(1..=240).suffix(" min"));
        ui.label("   Priority");
        ui.add(egui::DragValue::new(&mut b.priority).range(1..=100));
    });
    theme::toggle(ui, &mut b.blink_on_mail, "Blink the LED when mail changes an application");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let s = state.store.settings.busy_bar.clone();
        if ui.button("Test the connection").clicked() {
            let s = s.clone();
            state.settings_job(move || busybar::status(&s));
        }
        if theme::cta(ui, "Send now", theme::ORANGE, theme::PINK).clicked() {
            if state.store.settings.busy_bar.enabled {
                state.sync_busybar(false);
            } else {
                state.settings_ui.status = "⚠ Turn the sync on first.".into();
            }
        }
        if ui.button("Clear the display").clicked() {
            state.settings_job(move || busybar::clear(&s).map(|_| "Display cleared.".to_string()));
        }
    });
    if !state.bar_status.is_empty() {
        ui.label(RichText::new(&state.bar_status).size(11.0).color(theme::MUTED));
    }
    // Preview of the 72x16 front display.
    group(ui, "Preview", "");
    let overdue = state.store.overdue();
    let (company, due) = overdue.first().map(|r| (r.company.clone(), r.due.clone())).unwrap_or_default();
    let interviews = state.store.applications.rows.iter().filter(|r| r.stage == "interview").count();
    let headline = state.scripts.lock().unwrap().bar.headline(overdue.len() as i64, state.store.active().len() as i64, interviews as i64, &company, &due, state.new_mail_events as i64);
    let (rect, _) = ui.allocate_exact_size(vec2(360.0, 80.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::from_rgb(4, 4, 8));
    p.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, alpha(theme::ORANGE, 0.5)), egui::StrokeKind::Inside);
    match headline {
        Ok((top, bottom, color)) => {
            let c = Color32::from_hex(&color).unwrap_or(Color32::WHITE);
            p.text(rect.center() - vec2(0.0, 15.0), egui::Align2::CENTER_CENTER, top, egui::FontId::monospace(22.0), c);
            p.text(rect.center() + vec2(0.0, 17.0), egui::Align2::CENTER_CENTER, bottom, egui::FontId::monospace(11.0), Color32::from_rgb(200, 208, 224));
        }
        Err(e) => {
            p.text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::monospace(11.0), theme::RED);
        }
    }
}

fn mcp_tab(ui: &mut Ui, state: &mut AppState) {
    group(ui, "MCP server", "The same binary runs as an MCP server over stdio, so Claude Code and Claude Desktop can work with the portfolio.");
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or("dashboard".into());
    let command = format!("claude mcp add --scope user vchudaev-dashboard -- \"{exe}\" --mcp");
    theme::caption(ui, "Command");
    theme::inset().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(&command).monospace().size(11.0)).wrap());
    });
    ui.horizontal(|ui| {
        if ui.button("Copy").clicked() {
            ui.ctx().copy_text(command.clone());
            state.settings_ui.status = "✔ Copied.".into();
        }
        if theme::cta(ui, "Register in Claude Code", theme::VIOLET, theme::BLUE).on_hover_text("Also removes the vchudaev-site entry of the old SwiftUI app.").clicked() {
            state.settings_job(move || {
                if shell::which("claude").is_none() {
                    return Err("The claude CLI is not installed.".into());
                }
                let _ = shell::run("claude", &["mcp", "remove", "--scope", "user", "vchudaev-site"], None, None);
                let _ = shell::run("claude", &["mcp", "remove", "--scope", "user", "vchudaev-dashboard"], None, None);
                let r = shell::run("claude", &["mcp", "add", "--scope", "user", "vchudaev-dashboard", "--", &exe, "--mcp"], None, None);
                if r.ok() { Ok("Registered. Restart Claude Code sessions to see the tools.".into()) } else { Err(r.combined()) }
            });
        }
        if ui.button("Show what is registered").clicked() {
            state.settings_job(|| {
                let r = shell::run("claude", &["mcp", "get", "vchudaev-dashboard"], None, None);
                let text = r.combined().lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" · ");
                if r.ok() { Ok(text) } else { Err(if text.is_empty() { "vchudaev-dashboard is not registered.".into() } else { text }) }
            });
        }
    });
    theme::caption(ui, "Claude Desktop (claude_desktop_config.json)");
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or("dashboard".into());
    let json = format!("\"vchudaev-dashboard\": {{ \"command\": \"{exe}\", \"args\": [\"--mcp\"] }}");
    theme::inset().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(&json).monospace().size(11.0)).wrap());
    });
    if ui.button("Copy").clicked() {
        ui.ctx().copy_text(json);
    }
    let tools = mcp::tools();
    group(ui, &format!("{} tools", tools.len()), "Publishing through MCP pushes to GitHub, the same as the Publish screen.");
    for t in tools {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(150.0, 18.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.set_min_width(150.0);
                ui.label(RichText::new(t["name"].as_str().unwrap_or("")).monospace().color(theme::VIOLET));
            });
            ui.add(egui::Label::new(RichText::new(t["description"].as_str().unwrap_or("")).size(11.0).color(theme::MUTED)).wrap());
        });
    }
}

fn updates(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Updates", "The app watches its own git repository. When new commits land on the remote, it pulls, rebuilds and restarts.");
    theme::toggle(ui, &mut state.store.settings.update.check_on_start, "Check when the app starts");
    theme::toggle(ui, &mut state.store.settings.update.auto_install, "Install without asking");
    ui.add_space(4.0);
    theme::inset().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(format!("This build: v{} · commit {}", selfupdate::VERSION, selfupdate::BUILD_HASH)).monospace().size(11.0));
        ui.label(RichText::new(format!("Repo: {}", state.store.settings.repo_path("manager").display())).monospace().size(11.0).color(theme::MUTED));
        match &state.update {
            None => {
                ui.label(RichText::new("Not checked yet.").color(theme::MUTED));
            }
            Some(u) => {
                if let Some(e) = &u.error {
                    ui.label(RichText::new(e).color(theme::ORANGE));
                } else if !u.has_remote {
                    ui.label(RichText::new("The repo has no remote yet. Add a GitHub remote and updates start to work.").color(theme::ORANGE));
                } else if u.behind > 0 {
                    ui.label(RichText::new(format!("{} new commits wait on the remote.", u.behind)).color(theme::GREEN).strong());
                } else if u.needs_rebuild {
                    ui.label(RichText::new(format!("The repo is at {}, newer than this build.", u.head)).color(theme::GREEN));
                } else {
                    ui.label(RichText::new("Up to date.").color(theme::GREEN));
                }
                if !u.log.is_empty() {
                    ui.label(RichText::new(&u.log).monospace().size(11.0));
                }
            }
        }
    });
    ui.horizontal(|ui| {
        if state.update_busy {
            theme::spinner(ui, theme::GREEN);
            ui.label("Working…");
        } else {
            if ui.button("Check now").clicked() {
                state.check_update();
            }
            let ready = state.update.as_ref().is_some_and(|u| u.available());
            if theme::cta_enabled(ui, "Update and restart", theme::GREEN, theme::TEAL, ready).clicked() {
                state.install_update();
            }
        }
    });
    if !state.update_log.is_empty() {
        theme::caption(ui, "Build log");
        theme::inset().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let tail: Vec<&str> = state.update_log.lines().rev().take(18).collect();
            for line in tail.iter().rev() {
                ui.label(RichText::new(*line).monospace().size(11.0));
            }
        });
    }
}

fn scripts(ui: &mut Ui, state: &mut AppState) {
    group(ui, "Rune scripts", "Small scripts decide how mail is classified and what the Busy Bar shows. Edit them without a rebuild, then reload.");
    let dir = state.store.settings.repo_path("manager").join("scripts");
    let rows: Vec<(&str, &str, String, Option<String>)> = {
        let s = state.scripts.lock().unwrap();
        vec![
            ("mail_rules.rn", "classify(from, subject, body) → stage · follow_up_days()", s.mail.origin.clone(), s.mail.warning.clone()),
            ("busybar.rn", "headline(overdue, active, interviews, company, due, new_mail) → TOP|BOTTOM|#COLOR", s.bar.origin.clone(), s.bar.warning.clone()),
        ]
    };
    for (file, sig, origin, warning) in rows {
        theme::inset().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(file).monospace().strong());
                let builtin = origin == "built-in";
                theme::pill(ui, if warning.is_some() { "error, built-in runs" } else if builtin { "built-in" } else { "from file" }, if warning.is_some() { theme::RED } else if builtin { theme::GRAY } else { theme::GREEN });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open").clicked() {
                        let _ = shell::run("open", &["-t", &dir.join(file).to_string_lossy()], None, None);
                    }
                });
            });
            ui.label(RichText::new(sig).monospace().size(11.0).color(theme::MUTED));
            if let Some(w) = warning {
                ui.label(RichText::new(w).monospace().size(11.0).color(theme::RED));
            }
        });
    }
    ui.horizontal(|ui| {
        if theme::cta(ui, "Reload scripts", theme::RED, theme::ORANGE).clicked() {
            let fresh = Scripts::load(&state.store);
            let bad = fresh.mail.warning.is_some() || fresh.bar.warning.is_some();
            *state.scripts.lock().unwrap() = fresh;
            state.settings_ui.status = if bad { "⚠ A script has an error. The built-in copy runs.".into() } else { "✔ Scripts reloaded.".into() };
        }
        if ui.button("Open the folder").clicked() {
            let _ = shell::run("open", &[&dir.to_string_lossy()], None, None);
        }
    });
}

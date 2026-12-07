use super::theme::{self, alpha};
use super::{AppState, Msg, page_header, pane, split};
use crate::model::settings::{REPOS, repo_blurb, repo_label, repo_public};
use crate::{deploy, mcp, shell};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, Ui};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct PublishState {
    pub selected: BTreeMap<String, BTreeSet<String>>,
    /// Files that were ticked for the user once already.
    offered: BTreeSet<(String, String)>,
    pub messages: BTreeMap<String, String>,
    pub busy: Option<String>,
    pub log: String,
    /// Repo waiting for the "push to a public repo" confirmation.
    pub confirm: Option<String>,
    pub open: String,
}

impl AppState {
    /// Keeps ticks in step with what git reports. Files the app wrote in this
    /// session are ticked once; after that the user's choice stays.
    pub fn publish_sync_selection(&mut self) {
        for r in &self.repos {
            let changed: BTreeSet<String> = r.changed.iter().map(|f| f.path.clone()).collect();
            let sel = self.publish.selected.entry(r.kind.clone()).or_default();
            sel.retain(|f| changed.contains(f));
            for f in self.store.written.get(&r.kind).into_iter().flatten() {
                if changed.contains(f) && self.publish.offered.insert((r.kind.clone(), f.clone())) {
                    sel.insert(f.clone());
                }
            }
        }
    }

    fn start_publish(&mut self, kind: &str, push: bool) {
        let files: Vec<String> = self.publish.selected.get(kind).cloned().unwrap_or_default().into_iter().collect();
        let message = self.publish.messages.get(kind).cloned().unwrap_or_default();
        if files.is_empty() || message.trim().is_empty() {
            self.error("Tick at least one file and write a commit message.");
            return;
        }
        self.flush_drafts();
        let path = self.store.settings.repo_path(kind);
        let kind = kind.to_string();
        self.publish.busy = Some(kind.clone());
        self.publish.confirm = None;
        // The whole trip, from the commit to the live site, is followed and shown in 3D.
        self.deploy = Some(deploy::Run::new(&kind, false, self.now));
        let job = deploy::Job { kind: kind.clone(), repo: path, site_repo: self.store.settings.repo_path("site"), files, message, push };
        self.spawn(move |tx| {
            let tx2 = tx.clone();
            deploy::run(job, &|u| drop(tx.send(Msg::Deploy(u))), &|r| drop(tx2.send(Msg::Published(kind.clone(), r))));
        });
    }

    pub fn published(&mut self, kind: String, r: Result<String, String>) {
        self.publish.busy = None;
        match r {
            Ok(log) => {
                self.publish.log = log;
                if kind != "regen" {
                    self.publish.messages.remove(&kind);
                    self.toast(format!("{} is published.", repo_label(&kind)));
                    self.confetti = true;
                } else {
                    self.toast("PDF and DOCX are rebuilt.");
                }
            }
            Err(log) => {
                self.publish.log = log;
                self.error("The command failed. See the log on the Publish screen.");
            }
        }
        self.refresh_repos();
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    page_header(ui, "Publish", "Commit and push. A push to vchudaev_site starts GitHub Actions and redeploys vchudaev.dev.", |ui| {
        if state.repos_busy {
            theme::spinner(ui, theme::GREEN);
        } else if ui.button("Refresh").clicked() {
            state.refresh_repos();
        }
        match state.deploy.as_mut() {
            Some(run) if !run.open => {
                let label = if run.finished.is_some() { "Show last pipeline" } else { "Show pipeline (running)" };
                if theme::cta(ui, label, theme::VIOLET, theme::PINK).clicked() {
                    run.open = true;
                }
            }
            None => {
                if ui.button("Preview the deploy animation").on_hover_text("A dry run with made-up timings. Nothing is committed or pushed.").clicked() {
                    state.start_deploy_demo();
                }
            }
            _ => {}
        }
    });
    if state.publish.open.is_empty() {
        state.publish.open = state.repos.iter().find(|r| !r.changed.is_empty()).map(|r| r.kind.clone()).unwrap_or("journey".into());
    }
    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.0, 1.9], 10.0);
    pane(ui, cols[0], |ui| repo_list(ui, state));
    pane(ui, cols[1], |ui| repo_panel(ui, state));
}

fn repo_list(ui: &mut Ui, state: &mut AppState) {
    for kind in REPOS {
        let color = theme::repo_color(kind);
        let selected = state.publish.open == kind;
        let status = state.repos.iter().find(|r| r.kind == kind).cloned();
        let frame = if selected { theme::glass_tinted(color) } else { theme::glass() };
        let resp = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::icon_badge(ui, match kind { "journey" => "📇", "resume" => "📄", "site" => "🌐", _ => "📦" }, color, 34.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(repo_label(kind)).size(16.5).strong());
                            theme::pill(ui, if repo_public(kind) { "public" } else { "private" }, if repo_public(kind) { theme::ORANGE } else { theme::GRAY });
                        });
                        ui.label(RichText::new(repo_blurb(kind)).size(11.0).color(theme::MUTED));
                    });
                });
                ui.horizontal_wrapped(|ui| match &status {
                    None => {
                        ui.label(RichText::new("reading…").color(theme::FAINT));
                    }
                    Some(s) if !s.exists => {
                        theme::pill(ui, "folder is not a git repo", theme::RED);
                    }
                    Some(s) => {
                        theme::pill(ui, &format!("⎇ {}", s.branch), theme::BLUE);
                        if s.changed.is_empty() {
                            theme::pill(ui, "clean", theme::GREEN);
                        } else {
                            theme::pill(ui, &format!("{} changed", s.changed.len()), theme::ORANGE);
                        }
                        if s.ahead > 0 {
                            theme::pill(ui, &format!("↑{} to push", s.ahead), theme::VIOLET);
                        }
                        if s.behind > 0 {
                            theme::pill(ui, &format!("↓{} behind", s.behind), theme::PINK);
                        }
                        if s.remote.is_empty() {
                            theme::pill(ui, "no remote", theme::GRAY);
                        }
                    }
                });
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            state.publish.open = kind.to_string();
            state.publish.confirm = None;
        }
        ui.add_space(2.0);
    }
}

fn repo_panel(ui: &mut Ui, state: &mut AppState) {
    let kind = state.publish.open.clone();
    let color = theme::repo_color(&kind);
    let status = state.repos.iter().find(|r| r.kind == kind).cloned();
    theme::glass().show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        let Some(s) = status.filter(|s| s.exists) else {
            ui.label(RichText::new("This folder is not a git repository. Check the path in Settings → General.").color(theme::MUTED));
            return;
        };
        ui.horizontal(|ui| {
            theme::heading(ui, &format!("{} · {}", repo_label(&kind), s.branch));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kind == "resume" && ui.add_enabled(state.publish.busy.is_none(), egui::Button::new("📄  Rebuild PDF and DOCX")).clicked() {
                    state.publish.busy = Some("regen".into());
                    let settings = state.store.settings.clone();
                    let files = state.store.resume_files();
                    state.spawn(move |tx| {
                        let r = mcp::regenerate(&settings, &files).map(|out| format!("$ node resume-gen/generate.mjs\n{out}"));
                        let _ = tx.send(Msg::Published("regen".into(), r));
                    });
                }
                let sel = state.publish.selected.entry(kind.clone()).or_default();
                if !s.changed.is_empty() {
                    if ui.small_button("none").clicked() {
                        sel.clear();
                    }
                    if ui.small_button("all").clicked() {
                        *sel = s.changed.iter().map(|f| f.path.clone()).collect();
                    }
                }
            });
        });
        ui.label(RichText::new(&s.last_commit).size(11.0).color(theme::FAINT));

        let log_h = if state.publish.log.is_empty() { 0.0 } else { 150.0 };
        let list_h = (ui.available_height() - 150.0 - log_h).max(90.0);
        theme::inset().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical().id_salt("files").max_height(list_h).auto_shrink(false).show(ui, |ui| {
                if s.changed.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("✔").size(33.0).color(theme::GREEN));
                        ui.label(RichText::new("Nothing to commit.").color(theme::MUTED));
                    });
                }
                let sel = state.publish.selected.entry(kind.clone()).or_default();
                let mut show_diff = None;
                for f in &s.changed {
                    ui.horizontal(|ui| {
                        let mut on = sel.contains(&f.path);
                        if theme::toggle(ui, &mut on, "").changed() {
                            if on {
                                sel.insert(f.path.clone());
                            } else {
                                sel.remove(&f.path);
                            }
                        }
                        let code = f.code.trim();
                        let (label, c) = match code {
                            "??" | "A" => ("new", theme::GREEN),
                            "D" => ("deleted", theme::RED),
                            _ => ("changed", theme::YELLOW),
                        };
                        theme::pill(ui, label, c);
                        if ui.add(egui::Label::new(RichText::new(&f.path).monospace()).sense(egui::Sense::click())).on_hover_text("Show the diff").clicked() {
                            show_diff = Some(f.path.clone());
                        }
                    });
                }
                if let Some(path) = show_diff {
                    let d = shell::git(&["diff", "HEAD", "--", &path], &state.store.settings.repo_path(&kind));
                    state.publish.log = if d.stdout.is_empty() { format!("{path}: a new file, no diff against HEAD.") } else { d.stdout.chars().take(20_000).collect() };
                }
            });
        });

        let n = state.publish.selected.get(&kind).map(|s| s.len()).unwrap_or(0);
        let busy = state.publish.busy.is_some();
        let msg = state.publish.messages.entry(kind.clone()).or_default();
        ui.add(egui::TextEdit::singleline(msg).hint_text("Commit message").desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0)));
        let ready = n > 0 && !msg.trim().is_empty() && !busy;
        ui.horizontal_wrapped(|ui| {
            if busy {
                theme::spinner(ui, color);
                ui.label("Working…");
            } else if state.publish.confirm.as_deref() == Some(kind.as_str()) {
                ui.label(RichText::new(format!("{} is public. Push {n} file{} to GitHub?", repo_label(&kind), if n == 1 { "" } else { "s" })).color(theme::ORANGE).strong());
                if theme::cta(ui, "Yes, push", theme::ORANGE, theme::PINK).clicked() {
                    state.start_publish(&kind, true);
                }
                if ui.button("Cancel").clicked() {
                    state.publish.confirm = None;
                }
            } else {
                let can_push = !s.remote.is_empty();
                if theme::cta_enabled(ui, &format!("🚀  Commit and push {n} file{}", if n == 1 { "" } else { "s" }), theme::GREEN, theme::TEAL, ready && can_push).clicked() {
                    if repo_public(&kind) {
                        state.publish.confirm = Some(kind.clone());
                    } else {
                        state.start_publish(&kind, true);
                    }
                }
                if ui.add_enabled(ready, egui::Button::new("Commit only")).clicked() {
                    state.start_publish(&kind, false);
                }
                if !can_push {
                    ui.label(RichText::new("No remote: commits stay on this Mac.").size(11.0).color(theme::MUTED));
                }
            }
        });
        if !state.publish.log.is_empty() {
            ui.horizontal(|ui| {
                theme::caption(ui, "Log");
                if ui.small_button("clear").clicked() {
                    state.publish.log.clear();
                }
            });
            theme::inset().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical().id_salt("log").auto_shrink(false).show(ui, |ui| {
                    for line in state.publish.log.lines() {
                        let c = if line.starts_with('+') && !line.starts_with("+++") {
                            theme::GREEN
                        } else if line.starts_with('-') && !line.starts_with("---") {
                            theme::RED
                        } else if line.starts_with('$') || line.starts_with("@@") {
                            theme::TEAL
                        } else {
                            alpha(Color32::WHITE, 0.8)
                        };
                        ui.label(RichText::new(line).monospace().size(11.0).color(c));
                    }
                });
            });
        }
    });
}

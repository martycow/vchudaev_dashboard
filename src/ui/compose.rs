use super::theme::{self, alpha};
use super::{AppState, Msg, Section, page_header, pane, split};
use crate::ai;
use crate::model::settings::repo_label;
use crate::model::{ComposeTarget, Store};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, Ui, vec2};

pub struct ComposeState {
    pub target_id: String,
    pub path: String,
    pub need: String,
    pub include_private: bool,
    pub output: String,
    pub original: Option<String>,
    pub busy: bool,
    pub checking: bool,
    pub check_result: Option<String>,
    pub show_diff: bool,
}

impl ComposeState {
    pub fn new(store: &Store) -> Self {
        let mut s = Self {
            target_id: String::new(),
            path: String::new(),
            need: String::new(),
            include_private: false,
            output: String::new(),
            original: None,
            busy: false,
            checking: false,
            check_result: None,
            show_diff: false,
        };
        if let Some(t) = store.settings.targets.first() {
            let id = t.id.clone();
            s.set_target(store, &id);
        }
        s
    }

    pub fn set_target(&mut self, store: &Store, id: &str) {
        let Some(t) = store.settings.target(id) else { return };
        self.target_id = t.id.clone();
        self.path = t.path.clone();
        self.include_private = t.include_private;
        self.check_result = None;
        self.reload_original(store);
    }

    /// The target with the path as edited on screen.
    pub fn target(&self, store: &Store) -> Option<ComposeTarget> {
        let mut t = store.settings.target(&self.target_id)?.clone();
        if !self.path.trim().is_empty() {
            t.path = self.path.trim().to_string();
        }
        Some(t)
    }

    pub fn reload_original(&mut self, store: &Store) {
        self.original = self.target(store).and_then(|t| store.read_target(&t));
        self.output = self.original.clone().unwrap_or_default();
        self.show_diff = false;
    }
}

impl AppState {
    fn start_compose(&mut self) {
        let Some(t) = self.compose.target(&self.store) else { return };
        self.flush_drafts();
        self.compose.original = self.store.read_target(&t);
        let cards = self.store.cards_for_prompt(self.compose.include_private);
        let user = ai::user_prompt(&t, &self.compose.need, self.compose.original.as_deref(), &cards);
        let system = ai::system_prompt(&self.store.settings.style_guide);
        let settings = self.store.settings.clone();
        self.compose.busy = true;
        self.compose.check_result = None;
        self.compose.output.clear();
        self.spawn(move |tx| {
            let delta_tx = tx.clone();
            let mut last = std::time::Instant::now();
            let r = ai::complete(&settings, &system, &user, &mut |text| {
                if last.elapsed().as_millis() > 70 {
                    last = std::time::Instant::now();
                    let _ = delta_tx.send(Msg::ComposeDelta(text.to_string()));
                }
            });
            let _ = tx.send(Msg::ComposeDone(r.map(|t| ai::strip_fences(&t))));
        });
    }

    pub fn compose_done(&mut self, r: Result<String, String>) {
        self.compose.busy = false;
        match r {
            Ok(text) => {
                self.compose.output = text;
                self.compose.show_diff = self.compose.original.is_some();
                self.toast("Draft is ready. Review it, then save.");
            }
            Err(e) => {
                self.compose.output = self.compose.original.clone().unwrap_or_default();
                self.error(e);
            }
        }
    }

    fn start_check(&mut self) {
        let cards = self.store.cards_for_prompt(true);
        let (system, user) = ai::check_prompt(&self.compose.output, self.compose.original.as_deref(), &cards);
        let settings = self.store.settings.clone();
        self.compose.checking = true;
        self.spawn(move |tx| {
            let _ = tx.send(Msg::CheckDone(ai::complete(&settings, &system, &user, &mut |_| {})));
        });
    }

    pub fn check_done(&mut self, r: Result<String, String>) {
        self.compose.checking = false;
        match r {
            Ok(t) => self.compose.check_result = Some(t.trim().to_string()),
            Err(e) => self.error(e),
        }
    }

    fn save_compose(&mut self) {
        let Some(t) = self.compose.target(&self.store) else { return };
        let text = self.compose.output.clone();
        match self.store.write_target(&t, &text) {
            Ok(()) => {
                self.compose.original = Some(text);
                self.compose.show_diff = false;
                self.toast(format!("Saved {}. Publish it when you are ready.", t.path));
                self.refresh_repos();
            }
            Err(e) => self.error(e),
        }
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let engine = ai::PROVIDERS.iter().find(|p| p.0 == state.store.settings.provider).map(|p| p.1).unwrap_or("Claude API");
    page_header(ui, "Compose", "The AI writes a file from your fact cards and the current file. It may not add facts of its own.", |ui| {
        if ui.button(format!("💡  {engine}")).on_hover_text("Change the AI engine").clicked() {
            state.settings_ui.tab = super::settings::Tab::Ai;
            state.go(Section::Settings);
        }
    });
    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.0, 1.7], 10.0);
    pane(ui, cols[0], |ui| controls(ui, state));
    pane(ui, cols[1], |ui| result(ui, state));
}

fn controls(ui: &mut Ui, state: &mut AppState) {
    theme::glass().show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ScrollArea::vertical().id_salt("compose-controls").auto_shrink(false).show(ui, |ui| {
            theme::caption(ui, "Target");
            let targets = state.store.settings.targets.clone();
            let mut pick = None;
            for t in &targets {
                let selected = state.compose.target_id == t.id;
                let color = theme::repo_color(&t.repo);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let p = ui.painter();
                p.rect_filled(rect, 0.0, if selected { alpha(color, 0.22) } else { alpha(Color32::WHITE, 0.03 + 0.05 * hover) });
                if selected {
                    p.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, alpha(color, 0.85)), egui::StrokeKind::Inside);
                }
                p.rect_filled(egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::Vec2::splat(8.0)), 0.0, color);
                p.text(egui::pos2(rect.left() + 30.0, rect.center().y), egui::Align2::LEFT_CENTER, &t.name, egui::FontId::proportional(11.0), Color32::WHITE);
                p.text(egui::pos2(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, repo_label(&t.repo), egui::FontId::proportional(11.0), color);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    pick = Some(t.id.clone());
                }
                ui.add_space(-3.0);
            }
            if let Some(id) = pick {
                state.compose.set_target(&state.store, &id);
            }
            ui.add_space(8.0);
            theme::caption(ui, "File");
            let r = ui.add(egui::TextEdit::singleline(&mut state.compose.path).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).margin(vec2(8.0, 6.0)));
            if r.lost_focus() && !state.compose.busy {
                state.compose.reload_original(&state.store);
            }
            theme::caption(ui, "Current need");
            ui.add(
                egui::TextEdit::multiline(&mut state.compose.need)
                    .hint_text("What should change? Paste a vacancy here to tailor a resume or a cover letter. Leave empty to refresh the file from the cards.")
                    .desired_width(f32::INFINITY)
                    .desired_rows(8)
                    .margin(vec2(8.0, 6.0)),
            );
            theme::toggle(ui, &mut state.compose.include_private, "Let the AI read private cards");
            if state.compose.include_private {
                ui.label(RichText::new("Private cards serve as background only. Use this for files that stay in the private repo.").size(11.0).color(theme::ORANGE));
            }
            let n = state.store.cards_for_prompt(state.compose.include_private).len();
            ui.label(RichText::new(format!("{n} cards go into the prompt.")).size(11.0).color(theme::MUTED));
            ui.add_space(6.0);
            if state.compose.busy {
                ui.horizontal(|ui| {
                    theme::spinner(ui, theme::YELLOW);
                    ui.label("Writing…");
                });
            } else if theme::cta(ui, "✨  Compose", theme::VIOLET, theme::PINK).clicked() {
                state.start_compose();
            }
        });
    });
}

fn result(ui: &mut Ui, state: &mut AppState) {
    theme::glass().show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        let changed = state.compose.original.as_deref().unwrap_or("") != state.compose.output;
        ui.horizontal(|ui| {
            theme::heading(ui, if state.compose.original.is_some() { "File" } else { "New file" });
            if changed && !state.compose.busy {
                theme::pill(ui, "not saved", theme::ORANGE);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = changed && !state.compose.busy && !state.compose.output.trim().is_empty();
                if theme::cta_enabled(ui, "Save file", theme::GREEN, theme::TEAL, ready).clicked() {
                    state.save_compose();
                }
                if state.compose.checking {
                    theme::spinner(ui, theme::TEAL);
                } else if ui.add_enabled(ready, egui::Button::new("🔎  Check facts")).clicked() {
                    state.start_check();
                }
                if ui.add_enabled(changed && !state.compose.busy, egui::Button::new("Revert")).clicked() {
                    state.compose.reload_original(&state.store);
                }
                if state.compose.original.is_some() {
                    ui.toggle_value(&mut state.compose.show_diff, "Diff");
                }
            });
        });
        if let Some(check) = state.compose.check_result.clone() {
            let ok = check == "OK";
            theme::glass_tinted(if ok { theme::GREEN } else { theme::ORANGE }).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if ok { "✔  Every claim is backed by a card." } else { "⚠  Fact check found problems" }).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").clicked() {
                            state.compose.check_result = None;
                        }
                    });
                });
                if !ok {
                    ScrollArea::vertical().id_salt("check").max_height(130.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&check).size(11.0)).wrap());
                    });
                }
            });
        }
        ScrollArea::vertical().id_salt("compose-out").auto_shrink(false).show(ui, |ui| {
            if state.compose.show_diff && !state.compose.busy {
                diff_view(ui, state.compose.original.as_deref().unwrap_or(""), &state.compose.output);
            } else {
                ui.add_enabled(
                    !state.compose.busy,
                    egui::TextEdit::multiline(&mut state.compose.output)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(30)
                        .frame(egui::Frame::NONE),
                );
            }
        });
    });
}

fn diff_view(ui: &mut Ui, old: &str, new: &str) {
    use similar::{ChangeTag, TextDiff};
    let diff = TextDiff::from_lines(old, new);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut any = false;
    for change in diff.iter_all_changes() {
        let (mark, color, bg) = match change.tag() {
            ChangeTag::Delete => ("−", theme::RED, alpha(theme::RED, 0.12)),
            ChangeTag::Insert => ("+", theme::GREEN, alpha(theme::GREEN, 0.12)),
            ChangeTag::Equal => (" ", theme::MUTED, Color32::TRANSPARENT),
        };
        any |= change.tag() != ChangeTag::Equal;
        egui::Frame::new().fill(bg).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(format!("{mark} {}", change.value().trim_end_matches('\n'))).monospace().color(color)).wrap());
        });
    }
    if !any {
        ui.label(RichText::new("No changes against the saved file.").color(theme::MUTED));
    }
}

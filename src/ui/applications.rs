use super::theme::{self, alpha};
use super::{AppState, Section, field, page_header, pane, split};
use crate::model::applications::{STAGES, stage_icon, stage_label};
use crate::model::{JobApplication, date_in, today};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, vec2};

pub struct AppsState {
    pub search: String,
    /// all | active | attention | closed | a stage name
    pub filter: String,
    pub selected: Option<u32>,
    pub draft: Option<JobApplication>,
    pub dirty_since: Option<f64>,
    pub confirm_delete: bool,
}

impl Default for AppsState {
    fn default() -> Self {
        Self { search: String::new(), filter: "active".into(), selected: None, draft: None, dirty_since: None, confirm_delete: false }
    }
}

impl AppState {
    pub fn flush_application(&mut self) {
        if self.apps.dirty_since.take().is_none() {
            return;
        }
        let Some(draft) = self.apps.draft.clone() else { return };
        if let Some(row) = self.store.applications.rows.iter_mut().find(|r| r.number == draft.number) {
            if *row != draft {
                *row = draft;
                if let Err(e) = self.store.save_applications() {
                    self.error(e);
                }
                self.sync_busybar(false);
            }
        }
    }

    pub fn autosave_drafts(&mut self) {
        if self.apps.dirty_since.is_some_and(|t| self.now - t > 0.8) {
            self.flush_application();
        }
        if self.cards.dirty_since.is_some_and(|t| self.now - t > 0.8) {
            self.flush_card();
        }
    }

    fn select_application(&mut self, number: Option<u32>) {
        self.flush_application();
        self.apps.selected = number;
        self.apps.draft = None;
        self.apps.confirm_delete = false;
    }
}

fn passes(r: &JobApplication, filter: &str, today: &str) -> bool {
    match filter {
        "all" => true,
        "active" => r.is_active(),
        "attention" => r.is_overdue(today),
        "closed" => !r.is_active(),
        stage => r.stage == stage,
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let total = state.store.applications.rows.len();
    page_header(ui, "Applications", &format!("{total} rows in vchudaev_journey/Applications.md. Edits save by themselves."), |ui| {
        if theme::cta(ui, "+  New application", theme::BLUE, theme::VIOLET).clicked() {
            state.flush_application();
            let a = state.store.new_application();
            if let Err(e) = state.store.save_applications() {
                state.error(e);
            }
            state.apps.filter = "all".into();
            state.apps.selected = Some(a.number);
            state.apps.draft = None;
        }
        if state.mail_busy {
            theme::spinner(ui, theme::TEAL);
        } else if ui.button("✉  Check mail").clicked() {
            state.check_mail();
        }
    });

    let today = today();
    // First visit: open on a filter that has rows.
    let first = ui.ctx().data_mut(|d| !std::mem::replace(d.get_temp_mut_or_default::<bool>(egui::Id::new("apps-opened")), true));
    if first && state.apps.filter == "active" && !state.store.applications.rows.iter().any(|r| r.is_active()) {
        state.apps.filter = if state.store.overdue().is_empty() { "all".into() } else { "attention".into() };
    }
    // Filter chips with live counts.
    ui.horizontal_wrapped(|ui| {
        let rows = &state.store.applications.rows;
        let count = |f: &str| rows.iter().filter(|r| passes(r, f, &today)).count();
        let mut chips: Vec<(String, String, Color32)> = vec![
            ("active".into(), format!("Active {}", count("active")), theme::BLUE),
            ("attention".into(), format!("Needs attention {}", count("attention")), theme::ORANGE),
            ("all".into(), format!("All {total}"), theme::VIOLET),
        ];
        for s in STAGES {
            let n = count(s);
            if n > 0 {
                chips.push((s.to_string(), format!("{} {} {}", stage_icon(s), stage_label(s), n), theme::stage_color(s)));
            }
        }
        for (id, label, color) in chips {
            if theme::chip(ui, &label, state.apps.filter == id, color).clicked() {
                state.apps.filter = id;
            }
        }
    });
    ui.add_space(4.0);

    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.0, 1.05], 10.0);
    pane(ui, cols[0], |ui| list(ui, state, &today));
    pane(ui, cols[1], |ui| editor(ui, state, &today));
}

fn list(ui: &mut Ui, state: &mut AppState, today: &str) {
    theme::glass().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ui.add(egui::TextEdit::singleline(&mut state.apps.search).hint_text("🔍  Search company, role, notes").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        let mut rows: Vec<JobApplication> = state
            .store
            .applications
            .rows
            .iter()
            .filter(|r| passes(r, &state.apps.filter, today) && r.matches(&state.apps.search))
            .cloned()
            .collect();
        rows.reverse(); // newest first
        let mut select = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("Nothing matches this filter.").color(theme::MUTED)));
            }
            for r in &rows {
                let selected = state.apps.selected == Some(r.number);
                let color = theme::stage_color(&r.stage);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let p = ui.painter();
                let fill = if selected { alpha(color, 0.20) } else { alpha(Color32::WHITE, 0.03 + 0.05 * hover) };
                p.rect_filled(rect, 0.0, fill);
                if selected {
                    p.rect_stroke(rect, 0.0, Stroke::new(2.0, alpha(color, 0.8)), StrokeKind::Inside);
                }
                let stripe = egui::Rect::from_min_size(rect.left_top() + vec2(6.0, 12.0), vec2(4.0, rect.height() - 24.0));
                p.rect_filled(stripe, 0.0, color);
                let x = rect.left() + 20.0;
                p.text(egui::pos2(x, rect.top() + 19.0), egui::Align2::LEFT_CENTER, format!("{}", if r.company.is_empty() { "(no company)" } else { &r.company }), egui::FontId::proportional(16.5), Color32::WHITE);
                let sub = [r.role.as_str(), r.applied.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                // Cut the line so it never runs under the text on the right.
                let room = rect.width() - 20.0 - 150.0;
                let mut sub_galley = p.layout_no_wrap(sub.clone(), egui::FontId::proportional(11.0), theme::MUTED);
                let mut keep = sub.chars().count();
                while sub_galley.size().x > room && keep > 4 {
                    keep -= 3;
                    sub_galley = p.layout_no_wrap(format!("{}…", sub.chars().take(keep).collect::<String>().trim_end()), egui::FontId::proportional(11.0), theme::MUTED);
                }
                p.galley(egui::pos2(x, rect.top() + 40.0 - sub_galley.size().y / 2.0), sub_galley, theme::MUTED);
                p.text(egui::pos2(rect.right() - 12.0, rect.top() + 19.0), egui::Align2::RIGHT_CENTER, format!("{} {}", stage_icon(&r.stage), stage_label(&r.stage)), egui::FontId::proportional(11.0), color);
                if r.is_overdue(today) {
                    p.text(egui::pos2(rect.right() - 12.0, rect.top() + 40.0), egui::Align2::RIGHT_CENTER, format!("⏰ due {}", r.due), egui::FontId::proportional(11.0), theme::ORANGE);
                } else {
                    p.text(egui::pos2(rect.right() - 12.0, rect.top() + 40.0), egui::Align2::RIGHT_CENTER, format!("#{}", r.number), egui::FontId::proportional(11.0), theme::FAINT);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    select = Some(r.number);
                }
                ui.add_space(-2.0);
            }
        });
        if let Some(n) = select {
            state.select_application(Some(n));
        }
    });
}

fn editor(ui: &mut Ui, state: &mut AppState, today: &str) {
    if state.apps.draft.is_none() {
        if let Some(n) = state.apps.selected {
            state.apps.draft = state.store.applications.rows.iter().find(|r| r.number == n).cloned();
        }
    }
    let Some(mut d) = state.apps.draft.clone() else {
        theme::glass().show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("✉").size(44.0));
                ui.label(RichText::new("Pick an application").size(16.5).strong());
                ui.label(RichText::new("Stage, next step, due date and notes are edited here.").color(theme::MUTED));
            });
        });
        return;
    };
    let before = d.clone();
    let color = theme::stage_color(&d.stage);
    let mut cover_letter = false;
    let mut delete = false;
    theme::glass_tinted(color).show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ScrollArea::vertical().id_salt("app-editor").auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::icon_badge(ui, stage_icon(&d.stage), color, 40.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(if d.company.is_empty() { "New application" } else { &d.company }).size(22.0).strong());
                    ui.label(RichText::new(format!("#{}", d.number)).color(theme::MUTED).size(11.0));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if d.is_overdue(today) {
                        theme::pill(ui, "needs attention", theme::ORANGE);
                    }
                });
            });
            ui.add_space(6.0);
            theme::caption(ui, "Stage");
            ui.horizontal_wrapped(|ui| {
                for s in STAGES {
                    if theme::chip(ui, &format!("{} {}", stage_icon(s), stage_label(s)), d.stage == s, theme::stage_color(s)).clicked() {
                        d.stage = s.to_string();
                    }
                }
            });
            ui.add_space(4.0);
            ui.columns(2, |c| {
                field(&mut c[0], "Company", &mut d.company);
                field(&mut c[1], "Role", &mut d.role);
            });
            ui.columns(2, |c| {
                field(&mut c[0], "Location", &mut d.location);
                field(&mut c[1], "Applied (YYYY-MM-DD)", &mut d.applied);
            });
            ui.columns(2, |c| {
                field(&mut c[0], "Next step", &mut d.next_step);
                field(&mut c[1], "Due (YYYY-MM-DD)", &mut d.due);
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Set due:").size(11.0).color(theme::MUTED));
                for (label, days) in [("today", 0), ("+3 days", 3), ("+7 days", 7), ("+14 days", 14)] {
                    if ui.small_button(label).clicked() {
                        d.due = date_in(days);
                    }
                }
                if ui.small_button("clear").clicked() {
                    d.due.clear();
                }
            });
            theme::caption(ui, "Notes");
            ui.add(egui::TextEdit::multiline(&mut d.notes).desired_width(f32::INFINITY).desired_rows(6).margin(vec2(8.0, 6.0)));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::cta(ui, "✨  Cover letter with AI", theme::VIOLET, theme::PINK).clicked() {
                    cover_letter = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.apps.confirm_delete {
                        if ui.button(RichText::new("Yes, delete the row").color(theme::RED)).clicked() {
                            delete = true;
                        }
                        if ui.button("Keep").clicked() {
                            state.apps.confirm_delete = false;
                        }
                    } else if ui.button("Delete").clicked() {
                        state.apps.confirm_delete = true;
                    }
                });
            });
            let saved = state.apps.dirty_since.is_none();
            let note = match (&state.store.db_error, saved) {
                (_, false) => "Saving…",
                (None, true) => "Saved to the database · exported to Applications.md",
                (Some(_), true) => "Saved to Applications.md only (the database did not open)",
            };
            ui.label(RichText::new(note).size(11.0).color(theme::FAINT));
            let changes = state.store.application_history(d.number, 8);
            if !changes.is_empty() {
                ui.add_space(8.0);
                theme::caption(ui, "History");
                for c in &changes {
                    let what = match c.field.as_str() {
                        "added" => format!("added: {}", c.new),
                        "deleted" => format!("deleted: {}", c.old),
                        "notes" => "notes changed".to_string(),
                        f if c.old.is_empty() => format!("{f}: {}", c.new),
                        f if c.new.is_empty() => format!("{f}: {} removed", c.old),
                        f => format!("{f}: {} > {}", c.old, c.new),
                    };
                    ui.label(RichText::new(format!("{}  {}  {}", c.at, c.source, what)).size(11.0).color(theme::MUTED));
                }
            }
        });
    });
    if d != before {
        state.apps.dirty_since = Some(state.now);
    }
    state.apps.draft = Some(d.clone());
    if delete {
        state.apps.dirty_since = None;
        state.apps.draft = None;
        state.apps.selected = None;
        state.apps.confirm_delete = false;
        state.store.applications.rows.retain(|r| r.number != d.number);
        match state.store.save_applications() {
            Ok(()) => state.toast(format!("Deleted #{} {}. The journey repo still has it in git history.", d.number, d.company)),
            Err(e) => state.error(e),
        }
    }
    if cover_letter {
        state.flush_application();
        let file = crate::model::card::slug(&format!("{}-{}", d.company, d.role));
        state.compose.set_target(&state.store, "cover-letter");
        state.compose.path = format!("CoverLetters/Cover_Letter_{file}.md");
        state.compose.need = format!(
            "Cover letter for this application.\nCompany: {}\nRole: {}\nLocation: {}\nNotes: {}\n\nPaste the vacancy text below:\n",
            d.company, d.role, d.location, d.notes
        );
        state.compose.reload_original(&state.store);
        state.go(Section::Compose);
    }
}

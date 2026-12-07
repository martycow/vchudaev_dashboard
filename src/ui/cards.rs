use super::theme::{self, alpha};
use super::{AppState, Msg, field, page_header, pane, split};
use crate::ai;
use crate::model::card::{type_icon, type_label};
use crate::model::{CARD_TYPES, Card};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, vec2};

#[derive(Default)]
pub struct CardsState {
    pub search: String,
    pub filter: Option<String>,
    pub selected: Option<String>,
    pub draft: Option<Card>,
    pub tags: String,
    pub images: String,
    pub links: String,
    pub dirty_since: Option<f64>,
    pub confirm_delete: bool,
    pub capture_open: bool,
    pub capture_text: String,
    pub capture_busy: bool,
    pub capture_found: Vec<(bool, Card)>,
}

fn lines(s: &str) -> Vec<String> {
    s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

impl AppState {
    pub fn flush_card(&mut self) {
        if self.cards.dirty_since.take().is_none() {
            return;
        }
        let Some(card) = self.cards.draft.clone() else { return };
        if let Err(e) = self.store.update_card(&card) {
            self.error(e);
        }
    }

    fn select_card(&mut self, id: Option<String>) {
        self.flush_card();
        self.cards.selected = id;
        self.cards.draft = None;
        self.cards.confirm_delete = false;
    }

    pub fn capture_done(&mut self, r: Result<Vec<Card>, String>) {
        self.cards.capture_busy = false;
        match r {
            Ok(cards) if cards.is_empty() => self.toast("The notes hold nothing new: every fact is already on a card."),
            Ok(cards) => self.cards.capture_found = cards.into_iter().map(|c| (true, c)).collect(),
            Err(e) => self.error(e),
        }
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let total = state.store.cards.len();
    let private = state.store.cards.iter().filter(|c| c.private).count();
    page_header(ui, "Fact cards", &format!("{total} cards in vchudaev_journey/facts, {private} private. One card holds one fact."), |ui| {
        if theme::cta(ui, "+  New card", theme::VIOLET, theme::PINK).clicked() {
            state.flush_card();
            let mut c = Card::new();
            if let Some(t) = &state.cards.filter {
                c.r#type = t.clone();
            }
            c.title = format!("New {} card", type_label(&c.r#type).to_lowercase());
            match state.store.add_card(&c) {
                Ok(saved) => {
                    state.cards.selected = Some(saved.id);
                    state.cards.draft = None;
                }
                Err(e) => state.error(e),
            }
        }
        if ui.button("✨  Capture notes with AI").clicked() {
            state.cards.capture_open = true;
        }
    });
    ui.horizontal_wrapped(|ui| {
        if theme::chip(ui, &format!("All {total}"), state.cards.filter.is_none(), theme::VIOLET).clicked() {
            state.cards.filter = None;
        }
        for t in CARD_TYPES {
            let n = state.store.count(Some(t));
            if n == 0 {
                continue;
            }
            let selected = state.cards.filter.as_deref() == Some(t);
            if theme::chip(ui, &format!("{} {} {}", type_icon(t), type_label(t), n), selected, theme::type_color(t)).clicked() {
                state.cards.filter = if selected { None } else { Some(t.to_string()) };
            }
        }
    });
    ui.add_space(4.0);
    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.0, 1.25], 10.0);
    pane(ui, cols[0], |ui| list(ui, state));
    pane(ui, cols[1], |ui| editor(ui, state));
    capture_window(ui, state);
}

fn list(ui: &mut Ui, state: &mut AppState) {
    theme::glass().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ui.add(egui::TextEdit::singleline(&mut state.cards.search).hint_text("🔍  Search title, text, tags").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        let mut select = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let cards: Vec<&Card> = state
                .store
                .cards
                .iter()
                .filter(|c| state.cards.filter.as_ref().is_none_or(|t| &c.r#type == t) && c.matches(&state.cards.search))
                .collect();
            if cards.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("No cards match.").color(theme::MUTED)));
            }
            for c in cards {
                let selected = state.cards.selected.as_deref() == Some(c.id.as_str());
                let color = theme::type_color(&c.r#type);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let p = ui.painter();
                p.rect_filled(rect, 12.0, if selected { alpha(color, 0.20) } else { alpha(Color32::WHITE, 0.03 + 0.05 * hover) });
                if selected {
                    p.rect_stroke(rect, 12.0, Stroke::new(1.2, alpha(color, 0.8)), StrokeKind::Inside);
                }
                let badge = egui::Rect::from_center_size(egui::pos2(rect.left() + 28.0, rect.center().y), vec2(32.0, 32.0));
                theme::paint_badge(p, badge, type_icon(&c.r#type), color);
                let clip = p.with_clip_rect(rect.shrink2(vec2(8.0, 0.0)));
                let x = rect.left() + 54.0;
                clip.text(egui::pos2(x, rect.top() + 19.0), egui::Align2::LEFT_CENTER, &c.title, egui::FontId::proportional(14.0), Color32::WHITE);
                let sub = if c.subtitle().is_empty() { c.body.lines().next().unwrap_or("").chars().take(70).collect() } else { c.subtitle() };
                clip.text(egui::pos2(x, rect.top() + 39.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(12.0), theme::MUTED);
                if c.private {
                    let lock = egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), vec2(24.0, 24.0));
                    p.rect_filled(lock, 8.0, alpha(theme::INK, 0.9));
                    p.text(lock.center(), egui::Align2::CENTER_CENTER, "🔒", egui::FontId::proportional(12.0), theme::ORANGE);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    select = Some(c.id.clone());
                }
                ui.add_space(-2.0);
            }
        });
        if let Some(id) = select {
            state.select_card(Some(id));
        }
    });
}

fn editor(ui: &mut Ui, state: &mut AppState) {
    if state.cards.draft.is_none() {
        if let Some(c) = state.cards.selected.as_ref().and_then(|id| state.store.card(id)).cloned() {
            state.cards.tags = c.tags.join(", ");
            state.cards.images = c.images.join("\n");
            state.cards.links = c.links.join("\n");
            state.cards.draft = Some(c);
        }
    }
    let Some(mut d) = state.cards.draft.clone() else {
        theme::glass().show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("📇").size(46.0));
                ui.label(RichText::new("Pick a card").size(18.0).strong());
                ui.label(RichText::new("Cards are the only facts the AI may use when it writes a resume or a page.").color(theme::MUTED));
            });
        });
        return;
    };
    let before = (d.clone(), state.cards.tags.clone(), state.cards.images.clone(), state.cards.links.clone());
    let color = theme::type_color(&d.r#type);
    let mut delete = false;
    theme::glass_tinted(color).show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ScrollArea::vertical().id_salt("card-editor").auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::icon_badge(ui, type_icon(&d.r#type), color, 40.0);
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut d.title).font(egui::FontId::proportional(19.0)).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                    ui.label(RichText::new(format!("{}.md · updated {}", d.id, d.updated)).size(11.5).color(theme::FAINT));
                });
            });
            ui.add_space(4.0);
            theme::caption(ui, "Type");
            ui.horizontal_wrapped(|ui| {
                for t in CARD_TYPES {
                    if theme::chip(ui, &format!("{} {}", type_icon(t), type_label(t)), d.r#type == t, theme::type_color(t)).clicked() {
                        d.r#type = t.to_string();
                    }
                }
            });
            ui.columns(2, |c| {
                field(&mut c[0], "Organization", &mut d.org);
                field(&mut c[1], "Period", &mut d.period);
            });
            ui.columns(2, |c| {
                field(&mut c[0], "Tags (comma separated)", &mut state.cards.tags);
                c[1].vertical(|ui| {
                    theme::caption(ui, "Visibility");
                    ui.horizontal(|ui| {
                        if theme::chip(ui, "🌐 Public", !d.private, theme::GREEN).clicked() {
                            d.private = false;
                        }
                        if theme::chip(ui, "🔒 Private", d.private, theme::ORANGE).clicked() {
                            d.private = true;
                        }
                    });
                });
            });
            if d.private {
                ui.label(RichText::new("Private cards stay out of AI prompts for public targets.").size(12.0).color(theme::ORANGE));
            }
            theme::caption(ui, "Fact (Markdown)");
            ui.add(egui::TextEdit::multiline(&mut d.body).desired_width(f32::INFINITY).desired_rows(9).margin(vec2(10.0, 8.0)));
            ui.columns(2, |c| {
                c[0].vertical(|ui| {
                    theme::caption(ui, "Images (one path per line, relative to the resume repo)");
                    ui.add(egui::TextEdit::multiline(&mut state.cards.images).desired_width(f32::INFINITY).desired_rows(3).font(egui::TextStyle::Monospace));
                });
                c[1].vertical(|ui| {
                    theme::caption(ui, "Links (one per line)");
                    ui.add(egui::TextEdit::multiline(&mut state.cards.links).desired_width(f32::INFINITY).desired_rows(3).font(egui::TextStyle::Monospace));
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let saved = state.cards.dirty_since.is_none();
                ui.label(RichText::new(if saved { "Saved" } else { "Saving…" }).size(11.5).color(theme::FAINT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.cards.confirm_delete {
                        if ui.button(RichText::new("Yes, move to Trash").color(theme::RED)).clicked() {
                            delete = true;
                        }
                        if ui.button("Keep").clicked() {
                            state.cards.confirm_delete = false;
                        }
                    } else if ui.button("Delete").clicked() {
                        state.cards.confirm_delete = true;
                    }
                });
            });
        });
    });
    d.tags = state.cards.tags.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    d.images = lines(&state.cards.images);
    d.links = lines(&state.cards.links);
    if (&d, &state.cards.tags, &state.cards.images, &state.cards.links) != (&before.0, &before.1, &before.2, &before.3) {
        state.cards.dirty_since = Some(state.now);
    }
    state.cards.draft = Some(d.clone());
    if delete {
        state.cards.dirty_since = None;
        state.cards.draft = None;
        state.cards.selected = None;
        state.cards.confirm_delete = false;
        match state.store.delete_card(&d.id) {
            Ok(()) => state.toast(format!("Moved {}.md to the Trash.", d.id)),
            Err(e) => state.error(e),
        }
    }
}

/// Paste raw notes; the AI splits them into cards; you choose which to keep.
fn capture_window(ui: &mut Ui, state: &mut AppState) {
    if !state.cards.capture_open {
        return;
    }
    let mut open = true;
    let mut add = false;
    egui::Window::new("Capture notes")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 520.0])
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            if state.cards.capture_found.is_empty() {
                ui.label(RichText::new("Paste anything about your work: a brain dump, a chat export, old resume text. Russian is fine. The AI turns it into cards and skips what is already there.").color(theme::MUTED));
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut state.cards.capture_text).desired_width(f32::INFINITY).desired_rows(16));
                });
                ui.horizontal(|ui| {
                    if state.cards.capture_busy {
                        theme::spinner(ui, theme::VIOLET);
                        ui.label("Splitting into cards…");
                    } else if theme::cta_enabled(ui, "✨  Split into cards", theme::VIOLET, theme::PINK, !state.cards.capture_text.trim().is_empty()).clicked() {
                        state.cards.capture_busy = true;
                        let settings = state.store.settings.clone();
                        let (system, user) = ai::capture_prompt(&state.cards.capture_text, &state.store.cards);
                        state.spawn(move |tx| {
                            let r = ai::complete(&settings, &system, &user, &mut |_| {}).and_then(|raw| ai::parse_capture(&raw));
                            let _ = tx.send(Msg::Capture(r));
                        });
                    }
                });
            } else {
                ui.label(RichText::new("Untick what you do not want, then add the rest.").color(theme::MUTED));
                ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    for (keep, c) in &mut state.cards.capture_found {
                        theme::inset().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                theme::toggle(ui, keep, "");
                                theme::pill(ui, type_label(&c.r#type), theme::type_color(&c.r#type));
                                ui.label(RichText::new(&c.title).strong());
                                if c.private {
                                    theme::pill(ui, "private", theme::ORANGE);
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(&c.body).size(12.5).color(theme::MUTED)).wrap());
                        });
                    }
                });
                let n = state.cards.capture_found.iter().filter(|c| c.0).count();
                ui.horizontal(|ui| {
                    if theme::cta_enabled(ui, &format!("Add {n} cards"), theme::GREEN, theme::TEAL, n > 0).clicked() {
                        add = true;
                    }
                    if ui.button("Back").clicked() {
                        state.cards.capture_found.clear();
                    }
                });
            }
        });
    if add {
        let found = std::mem::take(&mut state.cards.capture_found);
        let mut n = 0;
        for (keep, c) in found {
            if keep && state.store.add_card(&c).is_ok() {
                n += 1;
            }
        }
        state.toast(format!("Added {n} cards."));
        state.cards.capture_text.clear();
        open = false;
    }
    state.cards.capture_open = open;
}

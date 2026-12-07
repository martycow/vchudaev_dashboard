use crate::app::Dash;
use crate::glass::Pane;
use crate::model::{CARD_TYPES, Card};
use crate::script::{nums, text};
use crate::ui::{self, Cx, alpha, badge, chip, field, font, header, label, paint_text, rect_of, rgb};
use bevy_egui::egui::{self, Align2, Color32, Id, LayerId, Rect, Sense, Ui, pos2, vec2};
use serde_json::Value;

fn kind_look(cx: &Cx, kind: &str) -> (String, String, Color32) {
    let v = cx.script.cached(&format!("kind/{kind}"), |s| s.call("card_kind", (kind.to_string(),)));
    (text(&v[0]), text(&v[1]), rgb(nums(&v[2], [0.7, 0.7, 0.8])))
}

/// Opens the editor on a card, or on a new one.
pub fn open(dash: &mut Dash, id: Option<&str>) {
    let card = match id {
        Some(id) => dash.store.card(id).cloned(),
        None if std::env::var("GLASS_SNAPSHOT").is_ok() => dash.store.cards.first().cloned(),
        None => Some(Card::new()),
    };
    if let Some(card) = card {
        dash.cards.tags = card.tags.join(", ");
        dash.cards.draft = Some(card);
        dash.cards.confirm_delete = false;
        dash.cards.opened = dash.now;
    }
}

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let purple = rgb([0.69, 0.36, 0.96]);
    let private = dash.store.cards.iter().filter(|c| c.private).count();
    let subtitle = format!("{} facts · {} private", dash.store.cards.len(), private);
    let mut add = false;
    header(cx, root, rect_of(&layout["header"]), "Fact Cards", &subtitle, |cx, ui| {
        add = ui::button(cx, ui, "new", "plus", "New", Some(purple), true);
        ui::search(cx, ui, "cards-search", &mut dash.cards.query);
    });
    if add {
        open(dash, None);
    }

    // The kinds: one glass chip each, the chosen one filled with its colour.
    let kinds = rect_of(&layout["kinds"]);
    cx.plain(root, "kinds", kinds, |cx, ui| {
        ui.set_clip_rect(kinds.expand(6.0));
        egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(2.0);
                let mut items = vec![(String::new(), "All".to_string(), "list".to_string(), purple, dash.store.cards.len())];
                for kind in CARD_TYPES {
                    let n = dash.store.count(Some(kind));
                    if n > 0 {
                        let (name, icon_name, color) = kind_look(cx, kind);
                        items.push((kind.to_string(), name, icon_name, color, n));
                    }
                }
                for (kind, name, icon_name, color, n) in items {
                    let on = dash.cards.kind == kind;
                    let caption = format!("{name}  {n}");
                    let width = ui.painter().layout_no_wrap(caption.clone(), font(13.0), Color32::WHITE).size().x + 46.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
                    let (response, r) = cx.bubble(ui, Id::new(("kind", &kind)), rect, 18.0, on.then_some((color, cx.theme.pill_tint)), 1.0);
                    let o = ui.opacity();
                    let ink = if on { Color32::WHITE } else { cx.theme.text };
                    crate::icons::icon(ui.painter(), &icon_name, pos2(r.left() + 21.0, r.center().y), 15.0, alpha(if on { Color32::WHITE } else { color }, o));
                    paint_text(ui.painter(), pos2(r.left() + 35.0, r.center().y), Align2::LEFT_CENTER, &caption, font(13.0), alpha(ink, o), if on { 1 } else { 0 });
                    if response.clicked() {
                        dash.cards.kind = kind;
                    }
                }
            });
        });
    });

    let grid = rect_of(&layout["grid"]);
    let tile = nums(&cx.script.cached("card_tile", |s| s.call("card_tile", ())), [236.0, 136.0, 14.0]);
    let mut pick: Option<String> = None;
    cx.plain(root, "grid", grid, |cx, ui| {
        ui.set_clip_rect(grid.expand2(vec2(6.0, 0.0)).intersect(cx.screen));
        let cards: Vec<&Card> = dash.store.cards.iter().filter(|c| dash.cards.kind.is_empty() || c.r#type == dash.cards.kind).filter(|c| c.matches(&dash.cards.query)).collect();
        let columns = (((grid.width() + tile[2]) / (tile[0] + tile[2])).floor() as usize).max(1);
        let width = (grid.width() - tile[2] * (columns as f32 - 1.0)) / columns as f32;
        let rows = cards.len().div_ceil(columns);
        egui::ScrollArea::vertical().show_rows(ui, tile[1] + tile[2] - ui.spacing().item_spacing.y, rows, |ui, range| {
            for row in range {
                let (line, _) = ui.allocate_exact_size(vec2(grid.width(), tile[1] + tile[2] - ui.spacing().item_spacing.y), Sense::hover());
                for col in 0..columns {
                    let Some(card) = cards.get(row * columns + col) else { break };
                    let rect = Rect::from_min_size(pos2(line.left() + (width + tile[2]) * col as f32, line.top() + 4.0), vec2(width, tile[1]));
                    if !ui.is_rect_visible(rect.expand(8.0)) {
                        continue;
                    }
                    let (name, icon_name, color) = kind_look(cx, &card.r#type);
                    let (response, r) = cx.bubble(ui, Id::new(("card", &card.id)), rect, cx.theme.bubble_radius, None, 1.0);
                    let o = ui.opacity();
                    badge(ui, Rect::from_min_size(r.left_top() + vec2(16.0, 16.0), vec2(32.0, 32.0)), &icon_name, color, 10.0);
                    if card.private {
                        let spot = Rect::from_min_max(pos2(r.right() - 84.0, r.top() + 20.0), pos2(r.right() - 12.0, r.top() + 46.0));
                        ui::place(ui, spot, egui::Layout::default(), |ui| chip(ui, "lock", "Private", Color32::from_rgb(255, 100, 95), false));
                    }
                    let inner = ui.painter().with_clip_rect(r.shrink2(vec2(14.0, 6.0)).intersect(ui.clip_rect()));
                    let galley = inner.layout(card.title.clone(), font(14.0), alpha(cx.theme.text, o), r.width() - 32.0);
                    let title_at = r.left_top() + vec2(16.0, 58.0);
                    let title_clip = Rect::from_min_size(title_at, vec2(r.width() - 30.0, 38.0)).intersect(ui.clip_rect());
                    let titled = ui.painter().with_clip_rect(title_clip);
                    titled.galley(title_at, galley.clone(), cx.theme.text);
                    titled.galley(title_at + vec2(0.45, 0.0), galley, cx.theme.text);
                    let sub = card.subtitle();
                    inner.text(pos2(r.left() + 16.0, r.bottom() - 14.0), Align2::LEFT_BOTTOM, if sub.is_empty() { name } else { sub }, font(11.5), alpha(cx.theme.soft, o * 0.66));
                    if response.clicked() {
                        pick = Some(card.id.clone());
                    }
                }
            }
        });
    });
    if let Some(id) = pick {
        open(dash, Some(&id));
    }
}

/// The card editor: a glass sheet over a dimmed window.
pub fn dialog(cx: &mut Cx, dash: &mut Dash, ctx: &egui::Context, rect: Rect) {
    if dash.cards.draft.is_none() {
        return;
    }
    let purple = rgb([0.69, 0.36, 0.96]);
    let age = ((cx.now - dash.cards.opened) / 0.45).clamp(0.0, 1.0);
    let s = crate::script::num(&cx.script.call("spring", (age,)).unwrap_or(Value::Null), age as f32);
    let opacity = (age as f32 * 3.0).min(1.0);
    let rect = Rect::from_center_size(rect.center() + vec2(0.0, (1.0 - s) * 40.0), rect.size() * (0.94 + 0.06 * s));
    cx.layer.push(Pane { rect: cx.screen, radius: 0.0, tint: [0.0; 3], tint_strength: 0.0, opacity: opacity * 0.6, glow: 0.0, clip: cx.screen, dim: true });
    cx.glass(rect, cx.theme.panel_radius + 4.0, None, opacity, 0.0, cx.screen);

    let mut save = false;
    let mut cancel = false;
    let mut delete = false;
    egui::Area::new(Id::new("card-dialog")).order(egui::Order::Middle).fixed_pos(cx.screen.min).show(ctx, |ui| {
        // The sheet takes every click, so nothing under it reacts.
        ui.interact(cx.screen, Id::new("card-dialog-shade"), Sense::click_and_drag());
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(24.0)), |ui| {
            ui.set_opacity(opacity);
            let Some(draft) = dash.cards.draft.as_mut() else { return };
            ui.horizontal(|ui| {
                label(ui, if draft.id.is_empty() { "New card" } else { &draft.id }, ui::rounded(20.0), cx.theme.text, 2);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(cx, ui, "private", &mut draft.private, Color32::from_rgb(255, 90, 85));
                    label(ui, "Private", font(13.0), cx.theme.soft, 0);
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for kind in CARD_TYPES {
                    let (name, icon_name, color) = kind_look(cx, kind);
                    if chip(ui, &icon_name, &name, color, draft.r#type == kind).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        draft.r#type = kind.to_string();
                    }
                }
            });
            ui.add_space(8.0);
            field(cx, ui, "card-title", "Title", &mut draft.title, 1);
            ui.columns(2, |cols| {
                field(cx, &mut cols[0], "card-org", "Organisation", &mut draft.org, 1);
                field(cx, &mut cols[1], "card-period", "Period", &mut draft.period, 1);
            });
            field(cx, ui, "card-tags", "Tags, comma separated", &mut dash.cards.tags, 1);
            label(ui, "Body (Markdown)", font(11.5), cx.theme.soft, 0);
            let body_height = (ui.available_height() - 58.0).max(80.0);
            egui::Frame::new().fill(cx.theme.well).stroke(egui::Stroke::new(1.0, cx.theme.line)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_min_height(body_height - 20.0);
                egui::ScrollArea::vertical().max_height(body_height - 20.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut draft.body).id_salt("card-body").desired_width(f32::INFINITY).desired_rows(8).font(ui::mono(12.5)).text_color(cx.theme.text));
                });
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                save = ui::button(cx, ui, "save", "check", "Save", Some(purple), !draft.title.trim().is_empty());
                cancel = ui::button(cx, ui, "cancel", "", "Cancel", None, true);
                if !draft.id.is_empty() {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let (word, tone) = if dash.cards.confirm_delete { ("Really move to Trash?", Some(Color32::from_rgb(235, 70, 65))) } else { ("Move to Trash", None) };
                        if ui::button(cx, ui, "delete", "trash", word, tone, true) {
                            if dash.cards.confirm_delete {
                                delete = true;
                            } else {
                                dash.cards.confirm_delete = true;
                            }
                        }
                    });
                }
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if save && let Some(mut card) = dash.cards.draft.take() {
        card.tags = dash.cards.tags.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
        let result = if card.id.is_empty() { dash.store.add_card(&card).map(|c| c.id) } else { dash.store.update_card(&card).map(|_| card.id.clone()) };
        match result {
            Ok(id) => dash.toast(format!("Saved the card {id}."), false),
            Err(e) => {
                dash.toast(e, true);
                dash.cards.draft = Some(card);
            }
        }
    }
    if delete && let Some(card) = dash.cards.draft.take() {
        let result = dash.store.delete_card(&card.id);
        dash.report(result, &format!("{}.md is in the Trash.", card.id));
    }
    if cancel {
        dash.cards.draft = None;
    }
    let _ = LayerId::background();
}

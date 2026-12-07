use crate::app::Dash;
use crate::model::applications::STAGES;
use crate::model::today;
use crate::ui::{self, Cx, alpha, field, font, header, label, paint_text, rect_of, rgb, stage_chip, stage_look};
use bevy_egui::egui::{self, Align2, Color32, Id, Rect, Ui, pos2};
use serde_json::Value;

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value, detail: f32) {
    let blue = rgb([0.2, 0.52, 1.0]);
    let total = dash.store.applications.rows.len();
    let subtitle = format!("{} active of {}", dash.store.active().len(), total);
    let mut add = false;
    header(cx, root, rect_of(&layout["header"]), "Applications", &subtitle, |cx, ui| {
        add = ui::button(cx, ui, "new", "plus", "New", Some(blue), true);
        ui::search(cx, ui, "apps-search", &mut dash.apps.query);
        ui::segments(cx, ui, "apps-filter", &["Active", "All", "Closed"], &mut dash.apps.filter, blue);
    });
    if add {
        let row = dash.store.new_application();
        let saved = dash.store.save_applications();
        dash.report(saved, &format!("Application #{} is added. Fill it in.", row.number));
        dash.apps.filter = 0;
        dash.apps.draft = Some(row);
    }

    let now = today();
    let chosen = dash.apps.draft.as_ref().map(|d| d.number);
    let mut pick = None;
    cx.panel(root, "list", rect_of(&layout["list"]), 8.0, |cx, ui| {
        let mut rows: Vec<_> = dash
            .store
            .applications
            .rows
            .iter()
            .filter(|r| match dash.apps.filter {
                0 => r.is_active(),
                2 => !r.is_active(),
                _ => true,
            })
            .filter(|r| r.matches(&dash.apps.query))
            .collect();
        rows.sort_by(|a, b| b.number.cmp(&a.number));
        if rows.is_empty() {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                label(ui, "Nothing here", font(16.0), cx.theme.text, 1);
                label(ui, "Change the filter or add an application.", font(13.0), cx.theme.soft, 0);
            });
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for r in rows {
                let on = chosen == Some(r.number);
                let (_, color) = stage_look(cx, &r.stage);
                let response = ui::row(cx, ui, Id::new(("app", r.number)), 52.0, on.then_some(alpha(blue, 0.38)), |ui, rect| {
                    let o = ui.opacity();
                    let c = pos2(rect.left() + 28.0, rect.center().y);
                    ui.painter().circle_filled(c, 15.0, alpha(color, o));
                    paint_text(ui.painter(), c, Align2::CENTER_CENTER, &r.number.to_string(), font(11.0), alpha(Color32::WHITE, o), 1);
                    let wide = rect.width() > 560.0;
                    let text_clip = Rect::from_min_max(rect.min, pos2(rect.right() - if wide { 330.0 } else { 130.0 }, rect.bottom()));
                    let clipped = ui.painter().with_clip_rect(text_clip.intersect(ui.clip_rect()));
                    paint_text(&clipped, pos2(rect.left() + 56.0, rect.top() + 8.0), Align2::LEFT_TOP, &r.company, font(14.0), alpha(cx.theme.text, o), 1);
                    clipped.text(pos2(rect.left() + 56.0, rect.top() + 29.0), Align2::LEFT_TOP, if r.role.is_empty() { &r.location } else { &r.role }, font(12.0), alpha(cx.theme.soft, o * 0.66));
                    if wide {
                        ui.painter().text(pos2(rect.right() - 140.0, rect.center().y), Align2::RIGHT_CENTER, &r.applied, font(11.5), alpha(cx.theme.faint, o));
                        if !r.due.is_empty() {
                            let late = r.is_overdue(&now);
                            let ink = if late { Color32::from_rgb(255, 90, 80) } else { cx.theme.soft };
                            crate::icons::icon(ui.painter(), "calendar", pos2(rect.right() - 304.0, rect.center().y), 13.0, alpha(ink, o * 0.8));
                            ui.painter().text(pos2(rect.right() - 292.0, rect.center().y), Align2::LEFT_CENTER, &r.due, font(11.5), alpha(ink, o * 0.8));
                        }
                    }
                    let chip = Rect::from_min_max(pos2(rect.right() - 122.0, rect.top() + 14.0), rect.right_bottom());
                    ui::place(ui, chip, egui::Layout::default(), |ui| stage_chip(cx, ui, &r.stage, false));
                });
                if response.clicked() {
                    pick = Some((r.clone(), on));
                }
            }
        });
    });
    if let Some((row, was_on)) = pick {
        dash.apps.draft = if was_on { None } else { Some(row) };
    }

    if detail <= 0.01 {
        return;
    }
    let mut save = false;
    let mut close = false;
    let editor = rect_of(&layout["editor"]);
    let history = dash.apps.draft.as_ref().map(|d| dash.store.application_history(d.number, 12)).unwrap_or_default();
    cx.glass(editor, cx.theme.panel_radius, None, detail.min(1.0) * cx.fade, 0.0, cx.screen);
    root.scope_builder(egui::UiBuilder::new().id_salt("editor").max_rect(editor.shrink(20.0)), |ui| {
        ui.set_clip_rect(editor.shrink(2.0).intersect(cx.screen));
        ui.set_opacity(detail.clamp(0.0, 1.0) * cx.fade);
        let Some(draft) = dash.apps.draft.as_mut() else { return };
        ui.horizontal(|ui| {
            label(ui, &format!("#{}", draft.number), ui::rounded(20.0), cx.theme.text, 2);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui::button(cx, ui, "close", "cross", "", None, true);
            });
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            field(cx, ui, "company", "Company", &mut draft.company, 1);
            field(cx, ui, "role", "Role", &mut draft.role, 1);
            field(cx, ui, "location", "Location", &mut draft.location, 1);
            label(ui, "Stage", font(11.5), cx.theme.soft, 0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for stage in STAGES {
                    if stage_chip(cx, ui, stage, draft.stage == stage).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        draft.stage = stage.to_string();
                    }
                }
            });
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                field(cx, &mut cols[0], "applied", "Applied", &mut draft.applied, 1);
                field(cx, &mut cols[1], "due", "Due", &mut draft.due, 1);
            });
            field(cx, ui, "next", "Next step", &mut draft.next_step, 1);
            field(cx, ui, "notes", "Notes", &mut draft.notes, 4);
            ui.add_space(4.0);
            save = ui::wide_button(cx, ui, "save", "check", "Save", blue, !draft.company.trim().is_empty());
            if !history.is_empty() {
                ui.add_space(10.0);
                label(ui, "History", font(11.5), cx.theme.soft, 0);
                for h in &history {
                    let dash_ = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
                    ui::paragraph(ui, &format!("{}: {} → {}", h.field, dash_(&h.old), dash_(&h.new)), 12.0, cx.theme.text);
                    label(ui, &format!("{} · {}", h.at, h.source), font(10.5), cx.theme.faint, 0);
                }
            }
        });
    });
    if save && let Some(draft) = dash.apps.draft.take() {
        if let Some(row) = dash.store.applications.rows.iter_mut().find(|r| r.number == draft.number) {
            *row = draft.clone();
        }
        let saved = dash.store.save_applications();
        dash.report(saved, &format!("Saved #{} ({}).", draft.number, draft.company));
    }
    if close {
        dash.apps.draft = None;
    }
}

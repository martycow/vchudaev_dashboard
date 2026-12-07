use super::curve;
use crate::app::Dash;
use crate::model::today;
use crate::script::{nums, text};
use crate::ui::{self, Cx, alpha, badge, font, header, label, paint_text, rect_of, rgb, rounded, section_title, stage_chip, stage_look};
use bevy_egui::egui::{self, Align2, Color32, Id, Rect, Sense, Ui, pos2, vec2};
use serde_json::Value;

/// One coloured glass bubble with a number in it.
pub fn stat(cx: &mut Cx, root: &mut Ui, name: &str, rect: Rect, item: &Value) -> bool {
    let mut clicked = false;
    cx.plain(root, name, rect, |cx, ui| {
        let color = rgb(nums(&item[3], [0.3, 0.5, 1.0]));
        let rect = ui.max_rect();
        let (response, r) = cx.bubble(ui, Id::new(name), rect, cx.theme.panel_radius, Some((color, cx.theme.bubble_tint)), 1.0);
        clicked = response.clicked();
        badge(ui, Rect::from_min_size(r.left_top() + vec2(18.0, 18.0), vec2(38.0, 38.0)), &text(&item[2]), color, 19.0);
        let o = ui.opacity();
        paint_text(ui.painter(), r.left_top() + vec2(18.0, 64.0), Align2::LEFT_TOP, &text(&item[1]), rounded(38.0), alpha(cx.theme.text, o), 2);
        ui.painter().text(r.left_top() + vec2(19.0, 112.0), Align2::LEFT_TOP, text(&item[0]), font(13.5), alpha(cx.theme.text, o * 0.86));
    });
    clicked
}

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let hour = chrono::Timelike::hour(&chrono::Local::now()) as i64;
    let greeting = cx.script.call("greeting", (hour, "Slava")).map(|v| text(&v)).unwrap_or_else(|| "Hello, Slava".into());
    let date = chrono::Local::now().format("%A, %B %-d, %Y").to_string();
    let mut reload = false;
    header(cx, root, rect_of(&layout["header"]), &greeting, &date, |cx, ui| {
        reload = ui::button(cx, ui, "reload", "reload", "Reload", None, true);
    });
    if reload {
        dash.reload();
        dash.toast("Everything is read again.", false);
    }

    let stats = cx.script.call("stats", (dash.store.active().len() as i64, dash.talks() as i64, dash.offers() as i64, dash.reply_rate() as i64, dash.store.cards.len() as i64)).unwrap_or(Value::Null);
    for (i, item) in stats.as_array().cloned().unwrap_or_default().iter().enumerate() {
        let name = format!("stat.{i}");
        if stat(cx, root, &name, rect_of(&layout[&name]), item) {
            dash.go(if text(&item[2]) == "stack" { "cards" } else { "applications" });
        }
    }

    cx.panel(root, "pipeline", rect_of(&layout["pipeline"]), 20.0, |cx, ui| {
        section_title(cx, ui, "chart", "Pipeline", rgb([0.25, 0.56, 1.0]));
        let rows = &dash.store.applications.rows;
        let total = rows.len().max(1) as f32;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for stage in crate::model::applications::STAGES {
                let n = rows.iter().filter(|r| r.stage == stage).count();
                if n == 0 {
                    continue;
                }
                let (icon_name, color) = stage_look(cx, stage);
                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                let o = ui.opacity();
                crate::icons::icon(ui.painter(), &icon_name, pos2(line.left() + 9.0, line.center().y), 15.0, alpha(color, o));
                let mut name = stage.to_string();
                name[..1].make_ascii_uppercase();
                ui.painter().text(pos2(line.left() + 26.0, line.center().y), Align2::LEFT_CENTER, name, font(13.5), alpha(color, o));
                let track = Rect::from_min_max(pos2(line.left() + 130.0, line.center().y - 5.0), pos2(line.right() - 44.0, line.center().y + 5.0));
                ui.painter().rect_filled(track, 5.0, alpha(cx.theme.text, 0.07 * o));
                // The bars grow in when the screen opens.
                let grow = (cx.since / 0.7).clamp(0.0, 1.0);
                let grow = 1.0 - (1.0 - grow).powi(3);
                let fill = Rect::from_min_size(track.min, vec2((track.width() * n as f32 / total * grow).max(10.0), 10.0));
                ui.painter().rect_filled(fill.expand(2.0).translate(vec2(0.0, 2.0)), 7.0, alpha(color, 0.22 * o));
                ui.painter().rect_filled(fill, 5.0, alpha(color, o));
                paint_text(ui.painter(), pos2(line.right() - 2.0, line.center().y), Align2::RIGHT_CENTER, &n.to_string(), font(13.5), alpha(cx.theme.text, o), 1);
            }
            if rows.is_empty() {
                label(ui, "No applications yet.", font(13.5), cx.theme.soft, 0);
            }
        });
    });

    let mut open_apps = false;
    cx.panel(root, "next", rect_of(&layout["next"]), 20.0, |cx, ui| {
        section_title(cx, ui, "calendar", "Next steps", rgb([1.0, 0.6, 0.14]));
        let now = today();
        let mut rows: Vec<_> = dash.store.applications.rows.iter().filter(|r| r.is_active() && (!r.due.is_empty() || !r.next_step.is_empty())).collect();
        rows.sort_by_key(|r| if r.due.is_empty() { "9".to_string() } else { r.due.clone() });
        if rows.is_empty() {
            label(ui, "Nothing is due. Enjoy the calm.", font(13.5), cx.theme.soft, 0);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for r in rows {
                let late = r.is_overdue(&now);
                let response = ui::row(cx, ui, Id::new(("next", r.number)), 46.0, None, |ui, rect| {
                    let o = ui.opacity();
                    let red = Color32::from_rgb(255, 90, 80);
                    ui.painter().circle_stroke(pos2(rect.left() + 16.0, rect.center().y), 6.0, egui::Stroke::new(1.4, alpha(if late { red } else { cx.theme.faint }, o)));
                    paint_text(ui.painter(), pos2(rect.left() + 34.0, rect.top() + 6.0), Align2::LEFT_TOP, &r.company, font(13.5), alpha(cx.theme.text, o), 1);
                    let sub = if r.next_step.is_empty() { &r.role } else { &r.next_step };
                    ui.painter().text(pos2(rect.left() + 34.0, rect.top() + 25.0), Align2::LEFT_TOP, sub, font(11.5), alpha(cx.theme.soft, o * 0.66));
                    let chip = Rect::from_min_max(pos2(rect.right() - 120.0, rect.top() + 11.0), rect.right_bottom());
                    ui::place(ui, chip, egui::Layout::default(), |ui| stage_chip(cx, ui, &r.stage, false));
                    ui.painter().text(pos2(rect.right() - 132.0, rect.center().y), Align2::RIGHT_CENTER, &r.due, font(11.5), alpha(if late { red } else { cx.theme.soft }, o * 0.74));
                });
                open_apps |= response.clicked();
            }
        });
    });
    if open_apps {
        dash.go("applications");
    }

    let mut open_analytics = false;
    cx.panel(root, "traffic", rect_of(&layout["traffic"]), 20.0, |cx, ui| {
        let teal = rgb([0.16, 0.74, 0.76]);
        ui.horizontal(|ui| {
            section_title(cx, ui, "globe", "vchudaev.dev", teal);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                label(ui, &format!("{} visits in 7 days", dash.report.total(7, |d| d.visits)), font(11.5), cx.theme.soft, 0);
            });
        });
        let plot = ui.available_rect_before_wrap().shrink2(vec2(0.0, 4.0));
        let values: Vec<f64> = dash.report.last(30).iter().map(|d| d.requests as f64).collect();
        if values.len() < 2 {
            label(ui, "No traffic data yet.", font(13.5), cx.theme.soft, 0);
        } else {
            curve(ui.painter(), plot, &values, teal, 2.4, ui.opacity());
        }
        open_analytics = ui.interact(plot, Id::new("traffic-open"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    });
    if open_analytics {
        dash.go("analytics");
    }

    let mut open_publish = false;
    cx.panel(root, "repos", rect_of(&layout["repos"]), 20.0, |cx, ui| {
        section_title(cx, ui, "box", "Repositories", rgb([0.24, 0.8, 0.42]));
        if dash.repos.is_empty() {
            label(ui, "Reading git…", font(13.5), cx.theme.soft, 0);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for repo in &dash.repos {
                let clean = repo.changed.is_empty();
                let response = ui::row(cx, ui, Id::new(("repo", &repo.kind)), 42.0, None, |ui, rect| {
                    let o = ui.opacity();
                    let dot = if clean { Color32::from_rgb(70, 220, 120) } else { Color32::from_rgb(255, 170, 50) };
                    ui.painter().circle_filled(pos2(rect.left() + 14.0, rect.center().y), 7.0, alpha(dot, 0.22 * o));
                    ui.painter().circle_filled(pos2(rect.left() + 14.0, rect.center().y), 3.6, alpha(dot, o));
                    let folder = std::path::Path::new(&repo.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    ui.painter().text(pos2(rect.left() + 30.0, rect.top() + 5.0), Align2::LEFT_TOP, folder, font(13.5), alpha(cx.theme.text, o));
                    ui.painter().text(pos2(rect.left() + 30.0, rect.top() + 23.0), Align2::LEFT_TOP, &repo.branch, font(11.0), alpha(cx.theme.soft, o * 0.66));
                    let state = if clean { "clean".to_string() } else { format!("{} changed", repo.changed.len()) };
                    ui.painter().text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, state, font(11.5), alpha(cx.theme.soft, o * 0.66));
                });
                open_publish |= response.clicked();
            }
        });
    });
    if open_publish {
        dash.go("publish");
    }
}

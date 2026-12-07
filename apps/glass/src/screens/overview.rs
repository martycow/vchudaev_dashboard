use super::curve;
use crate::app::Dash;
use crate::model::today;
use crate::script::{num, nums, text, to_rune};
use crate::ui::{self, Cx, alpha, badge, font, header, label, paint_text, rect_of, rgb, rounded, section_title, stage_chip};
use bevy_egui::egui::{self, Align2, Id, Rect, Sense, Ui, pos2, vec2};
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

/// What the script gets to build the screen from.
fn data(cx: &Cx, dash: &Dash) -> Value {
    let now = chrono::Local::now();
    let today = today();
    let rows = &dash.store.applications.rows;
    let pipeline: Vec<Value> = crate::model::applications::STAGES
        .iter()
        .map(|stage| serde_json::json!({"stage": stage, "count": rows.iter().filter(|r| r.stage == *stage).count()}))
        .collect();
    let mut due: Vec<_> = rows.iter().filter(|r| r.is_active() && (!r.due.is_empty() || !r.next_step.is_empty())).collect();
    due.sort_by_key(|r| if r.due.is_empty() { "9".to_string() } else { r.due.clone() });
    let next: Vec<Value> = due
        .iter()
        .map(|r| serde_json::json!({"company": r.company, "role": r.role, "next_step": r.next_step, "due": r.due, "stage": r.stage, "late": r.is_overdue(&today)}))
        .collect();
    let repos: Vec<Value> = dash
        .repos
        .iter()
        .map(|repo| {
            let name = std::path::Path::new(&repo.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            serde_json::json!({"name": name, "branch": repo.branch, "changed": repo.changed.len()})
        })
        .collect();
    serde_json::json!({
        "name": "Slava",
        "hour": chrono::Timelike::hour(&now),
        "date": now.format("%A, %B %-d, %Y").to_string(),
        "since": cx.since as f64,
        "counts": {
            "active": dash.store.active().len(),
            "talks": dash.talks(),
            "offers": dash.offers(),
            "reply_rate": dash.reply_rate() as i64,
            "cards": dash.store.cards.len(),
        },
        "pipeline": pipeline,
        "total": rows.len(),
        "next": next,
        "visits": dash.report.total(7, |d| d.visits),
        "traffic": dash.report.last(30).iter().map(|d| d.requests).collect::<Vec<_>>(),
        "repos": repos,
        "repos_ready": !dash.repos.is_empty(),
    })
}

/// One thing inside a panel, as the script described it. Returns true when it was clicked.
fn item(cx: &mut Cx, ui: &mut Ui, id: Id, item: &Value) -> bool {
    let o = ui.opacity();
    let color = rgb(nums(&item["color"], [0.6, 0.6, 0.7]));
    match item["kind"].as_str().unwrap_or("") {
        "bar" => {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            crate::icons::icon(ui.painter(), &text(&item["icon"]), pos2(line.left() + 9.0, line.center().y), 15.0, alpha(color, o));
            ui.painter().text(pos2(line.left() + 26.0, line.center().y), Align2::LEFT_CENTER, text(&item["label"]), font(13.5), alpha(color, o));
            let track = Rect::from_min_max(pos2(line.left() + 130.0, line.center().y - 5.0), pos2(line.right() - 44.0, line.center().y + 5.0));
            ui.painter().rect_filled(track, 5.0, alpha(cx.theme.text, 0.07 * o));
            let share = num(&item["share"], 0.0).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(track.min, vec2((track.width() * share).max(10.0), 10.0));
            ui.painter().rect_filled(fill.expand(2.0).translate(vec2(0.0, 2.0)), 7.0, alpha(color, 0.22 * o));
            ui.painter().rect_filled(fill, 5.0, alpha(color, o));
            let count = item["count"].as_i64().map(|n| n.to_string()).unwrap_or_else(|| text(&item["count"]));
            paint_text(ui.painter(), pos2(line.right() - 2.0, line.center().y), Align2::RIGHT_CENTER, &count, font(13.5), alpha(cx.theme.text, o), 1);
            false
        }
        "row" => {
            let stage = text(&item["stage"]);
            let ring = item["mark"] == "ring";
            let response = ui::row(cx, ui, id, if stage.is_empty() { 42.0 } else { 46.0 }, None, |ui, rect| {
                let o = ui.opacity();
                let mark = pos2(rect.left() + 15.0, rect.center().y);
                if ring {
                    ui.painter().circle_stroke(mark, 6.0, egui::Stroke::new(1.4, alpha(color, o)));
                } else {
                    ui.painter().circle_filled(mark, 7.0, alpha(color, 0.22 * o));
                    ui.painter().circle_filled(mark, 3.6, alpha(color, o));
                }
                paint_text(ui.painter(), pos2(rect.left() + 32.0, rect.top() + 5.0), Align2::LEFT_TOP, &text(&item["title"]), font(13.5), alpha(cx.theme.text, o), if ring { 1 } else { 0 });
                ui.painter().text(pos2(rect.left() + 32.0, rect.top() + 24.0), Align2::LEFT_TOP, text(&item["sub"]), font(11.5), alpha(cx.theme.soft, o * 0.66));
                let mut right = rect.right() - 8.0;
                if !stage.is_empty() {
                    let chip = Rect::from_min_max(pos2(rect.right() - 120.0, rect.top() + 11.0), rect.right_bottom());
                    ui::place(ui, chip, egui::Layout::default(), |ui| stage_chip(cx, ui, &stage, false));
                    right = rect.right() - 132.0;
                }
                ui.painter().text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, text(&item["right"]), font(11.5), alpha(cx.theme.soft, o * 0.74));
            });
            response.clicked()
        }
        "chart" => {
            let plot = ui.available_rect_before_wrap().shrink2(vec2(0.0, 4.0));
            let values: Vec<f64> = item["values"].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default();
            curve(ui.painter(), plot, &values, color, 2.4, o);
            ui.interact(plot, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        }
        _ => {
            label(ui, &text(&item["text"]), font(13.5), cx.theme.soft, 0);
            false
        }
    }
}

/// Draws the screen that `overview` in glass.rn describes: bubbles and panels with their items.
pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let screen = cx.screen;
    let view = cx.script.call("overview", (to_rune(data(cx, dash)), screen.width() as f64, screen.height() as f64)).unwrap_or(Value::Null);
    let title = if view.is_null() { "Overview".to_string() } else { text(&view["title"]) };
    let mut reload = false;
    header(cx, root, rect_of(&layout["header"]), &title, &text(&view["subtitle"]), |cx, ui| {
        reload = ui::button(cx, ui, "reload", "reload", "Reload", None, true);
    });
    if reload {
        dash.reload();
        dash.toast("Everything is read again.", false);
    }
    if view.is_null() {
        // The script could not build the screen; say why, in place of the screen.
        let why = cx.script.problem("overview").unwrap_or_else(|| "overview() gave no answer".into());
        let rect = Rect::from_min_max(pos2(rect_of(&layout["header"]).left() - 6.0, rect_of(&layout["header"]).bottom() + 14.0), screen.max - vec2(18.0, 18.0));
        cx.panel(root, "overview-problem", rect, 24.0, |cx, ui| {
            section_title(cx, ui, "wand", "glass.rn could not build this screen", rgb([1.0, 0.36, 0.34]));
            ui::paragraph(ui, &why, 13.5, cx.theme.soft);
        });
        return;
    }

    let mut go = String::new();
    for (i, node) in view["nodes"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let name = format!("node.{i}");
        let rect = rect_of(&node["rect"]);
        let target = text(&node["go"]);
        if node["kind"] == "stat" {
            // The bubble reads [label, value, icon, colour].
            let bubble = serde_json::json!([node["label"], node["value"], node["icon"], node["color"]]);
            if stat(cx, root, &name, rect, &bubble) && !target.is_empty() {
                go = target;
            }
            continue;
        }
        let mut clicked = false;
        cx.panel(root, &name, rect, 20.0, |cx, ui| {
            ui.horizontal(|ui| {
                section_title(cx, ui, &text(&node["icon"]), &text(&node["title"]), rgb(nums(&node["color"], [0.25, 0.56, 1.0])));
                let note = text(&node["note"]);
                if !note.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        label(ui, &note, font(11.5), cx.theme.soft, 0);
                    });
                }
            });
            let items = node["items"].as_array().cloned().unwrap_or_default();
            // A chart takes the rest of the panel; lists scroll.
            if items.iter().any(|it| it["kind"] == "chart") {
                for (j, it) in items.iter().enumerate() {
                    clicked |= item(cx, ui, Id::new((&name, j)), it);
                }
            } else {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (j, it) in items.iter().enumerate() {
                        clicked |= item(cx, ui, Id::new((&name, j)), it);
                    }
                });
            }
        });
        if clicked && !target.is_empty() {
            go = target;
        }
    }
    if !go.is_empty() {
        dash.go(&go);
    }
}

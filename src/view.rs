//! Draws what glass.rn describes. A screen function in the script returns a tree of nodes
//! (panels, rows, fields, buttons…); this module turns each node into glass and text, keeps
//! the values of bound fields in `Dash::ui`, and collects the actions that clicks ask for.

use crate::script::{num, nums, text};
use crate::ui::{self, Cx, alpha, badge, chip, field, font, label, mono, paint_text, rect_of, rgb, section_title, stage_chip};
use bevy_egui::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use serde_json::{Map, Value};

pub type State = Map<String, Value>;

/// The bound values and the actions gathered while one frame is drawn.
pub struct Draw<'a> {
    pub st: &'a mut State,
    pub out: Vec<Value>,
}

impl Draw<'_> {
    fn fire(&mut self, node: &Value) {
        if node["on"].is_array() {
            self.out.push(node["on"].clone());
        }
    }
}

fn color(v: &Value, default: Color32) -> Color32 {
    if v.is_array() { rgb(nums(v, [0.6, 0.6, 0.7])) } else { default }
}

/// "soft", "faint", "white", a colour list, or the normal text colour.
fn ink(cx: &Cx, v: &Value) -> Color32 {
    match v.as_str() {
        Some("soft") => cx.theme.soft,
        Some("faint") => cx.theme.faint,
        Some("white") => Color32::WHITE,
        _ => color(v, cx.theme.text),
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

/// A smooth line chart with a fading fill under it. Returns the plotted points.
pub fn curve(painter: &egui::Painter, rect: Rect, values: &[f64], color: Color32, width: f32, opacity: f32) -> Vec<Pos2> {
    if values.len() < 2 {
        return vec![];
    }
    let top = values.iter().cloned().fold(1.0_f64, f64::max);
    let at = |i: usize| pos2(rect.left() + rect.width() * i as f32 / (values.len() - 1) as f32, rect.bottom() - rect.height() * (values[i] / top) as f32 * 0.94);
    let knots: Vec<Pos2> = (0..values.len()).map(at).collect();
    // Catmull-Rom through the knots, kept inside the plot.
    let mut points = vec![];
    for i in 0..knots.len() - 1 {
        let p0 = knots[i.saturating_sub(1)];
        let (p1, p2) = (knots[i], knots[i + 1]);
        let p3 = knots[(i + 2).min(knots.len() - 1)];
        for s in 0..10 {
            let t = s as f32 / 10.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            points.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y).clamp(rect.top(), rect.bottom())));
        }
    }
    points.push(*knots.last().unwrap());
    let mut mesh = egui::Mesh::default();
    for p in &points {
        mesh.colored_vertex(*p, alpha(color, 0.42 * opacity));
        mesh.colored_vertex(pos2(p.x, rect.bottom()), alpha(color, 0.0));
    }
    for i in 0..points.len() as u32 - 1 {
        mesh.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        mesh.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(points, Stroke::new(width, alpha(color, opacity))));
    knots
}

/// One coloured glass bubble with a number in it.
fn stat(cx: &mut Cx, root: &mut Ui, d: &mut Draw, name: &str, node: &Value) {
    cx.plain(root, name, rect_of(&node["rect"]), |cx, ui| {
        let tint = color(&node["color"], rgb([0.3, 0.5, 1.0]));
        let rect = ui.max_rect();
        let (response, r) = cx.bubble(ui, Id::new(name), rect, cx.theme.panel_radius, Some((tint, cx.theme.bubble_tint)), 1.0);
        if response.clicked() {
            d.fire(node);
        }
        badge(ui, Rect::from_min_size(r.left_top() + vec2(18.0, 18.0), vec2(38.0, 38.0)), &text(&node["icon"]), tint, 19.0);
        let o = ui.opacity();
        // With a note (a second, quieter line) everything sits a little higher.
        let note = text(&node["note"]);
        let lift = if note.is_empty() { 0.0 } else { 8.0 };
        paint_text(ui.painter(), r.left_top() + vec2(18.0, 64.0 - lift), Align2::LEFT_TOP, &text(&node["value"]), ui::rounded(38.0), alpha(cx.theme.text, o), 2);
        paint_text(ui.painter(), r.left_top() + vec2(19.0, 112.0 - lift), Align2::LEFT_TOP, &text(&node["label"]), font(13.5), alpha(cx.theme.text, o * 0.86), if node["selected"] == true { 1 } else { 0 });
        if !note.is_empty() {
            ui.painter().text(r.left_top() + vec2(19.0, 123.0), Align2::LEFT_TOP, note, font(11.0), alpha(cx.theme.soft, o));
        }
        if node["selected"] == true {
            ui.painter().circle_filled(r.right_top() + vec2(-24.0, 24.0), 4.0, alpha(tint, o));
        }
        let hint = text(&node["hint"]);
        if !hint.is_empty() {
            response.on_hover_text(hint);
        }
    });
}

/// Draws the placed nodes of a screen: bubbles, glass panels and bare areas.
pub fn nodes(cx: &mut Cx, root: &mut Ui, d: &mut Draw, nodes: &Value) {
    for (i, node) in list(nodes).iter().enumerate() {
        let name = node["key"].as_str().map(String::from).unwrap_or_else(|| format!("node.{i}"));
        let rect = rect_of(&node["rect"]);
        let id = Id::new(&name);
        match node["kind"].as_str().unwrap_or("") {
            "stat" => stat(cx, root, d, &name, node),
            "flow" => flow(cx, root, d, id, rect, node),
            "plain" => cx.plain(root, &name, rect, |cx, ui| {
                ui.set_clip_rect(rect.expand2(vec2(num(&node["bleed"], 6.0), num(&node["bleed_y"], 6.0))).intersect(cx.screen));
                items(cx, ui, d, id, &node["items"]);
            }),
            "panel" if node["arrive"] == false => {
                // A panel that the script animates itself (a side editor that slides open).
                let opacity = num(&node["opacity"], 1.0).clamp(0.0, 1.0) * cx.fade;
                if rect.is_positive() && opacity > 0.01 {
                    cx.glass(rect, cx.theme.panel_radius, None, opacity, 0.0, cx.screen);
                    root.scope_builder(egui::UiBuilder::new().id_salt(&name).max_rect(rect.shrink(num(&node["pad"], 20.0))), |ui| {
                        ui.set_clip_rect(rect.shrink(2.0).intersect(cx.screen));
                        ui.set_opacity(opacity);
                        items(cx, ui, d, id, &node["items"]);
                    });
                }
            }
            "panel" => cx.panel(root, &name, rect, num(&node["pad"], 20.0), |cx, ui| items(cx, ui, d, id, &node["items"])),
            _ => {}
        }
    }
}

/// The controls at the right of the header, laid out from the right edge.
pub fn tools(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, tools: &Value) {
    items(cx, ui, d, Id::new("tools"), tools);
}

/// A sheet over a dimmed window. The script gives its place and opacity (so it springs in).
pub fn dialog(cx: &mut Cx, ctx: &egui::Context, d: &mut Draw, node: &Value) {
    let rect = rect_of(&node["rect"]);
    let opacity = num(&node["opacity"], 1.0).clamp(0.0, 1.0);
    cx.layer.push(crate::glass::Pane { rect: cx.screen, radius: 0.0, tint: [0.0; 3], tint_strength: 0.0, opacity: opacity * num(&node["dim"], 0.6), glow: 0.0, clip: cx.screen, dim: true });
    cx.glass(rect, cx.theme.panel_radius + 4.0, None, opacity, 0.0, cx.screen);
    egui::Area::new(Id::new("dialog")).order(egui::Order::Middle).fixed_pos(cx.screen.min).show(ctx, |ui| {
        // The sheet takes every click, so nothing under it reacts.
        ui.interact(cx.screen, Id::new("dialog-shade"), Sense::click_and_drag());
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(num(&node["pad"], 24.0))), |ui| {
            ui.set_opacity(opacity);
            items(cx, ui, d, Id::new("dialog-items"), &node["items"]);
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && node["on_escape"].is_array() {
        d.out.push(node["on_escape"].clone());
    }
}

/// Draws a list of nodes one under another (or side by side inside an hbox).
pub fn items(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, id: Id, nodes: &Value) {
    for (i, node) in list(nodes).iter().enumerate() {
        let id = match node["key"].as_str() {
            Some(key) => id.with(key),
            None => id.with(i),
        };
        item(cx, ui, d, id, node);
    }
}

fn item(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, id: Id, node: &Value) {
    if node.is_array() {
        return items(cx, ui, d, id, node);
    }
    let o = ui.opacity();
    let tint = color(&node["color"], cx.theme.accent);
    let name = node["id"].as_str().map(String::from).unwrap_or_else(|| format!("{id:?}"));
    match node["kind"].as_str().unwrap_or("") {
        "title" => {
            ui.horizontal(|ui| {
                ui.add_space(num(&node["indent"], 0.0));
                section_title(cx, ui, &text(&node["icon"]), &text(&node["text"]), tint);
                let note = text(&node["note"]);
                if !note.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        label(ui, &note, font(11.5), cx.theme.soft, 0);
                    });
                }
            });
            ui.add_space(num(&node["after"], 4.0));
        }
        "heading" => {
            label(ui, &text(&node["text"]), ui::rounded(num(&node["size"], 20.0)), cx.theme.text, 2);
        }
        "text" => {
            let size = num(&node["size"], 13.5);
            let paint = ink(cx, &node["tone"]);
            let s = text(&node["text"]);
            if node["wrap"] == true {
                ui::paragraph(ui, &s, size, paint);
            } else {
                label(ui, &s, if node["mono"] == true { mono(size) } else { font(size) }, paint, node["weight"].as_u64().unwrap_or(0) as u8);
            }
        }
        "space" => {
            ui.add_space(num(&node["size"], 6.0));
        }
        // A bare icon in a line of text.
        "icon" => {
            let size = num(&node["size"], 15.0);
            let (spot, _) = ui.allocate_exact_size(vec2(size + 3.0, size + 4.0), Sense::hover());
            crate::icons::icon(ui.painter(), &text(&node["icon"]), spot.center(), size, alpha(color(&node["color"], cx.theme.soft), o));
        }
        "empty" => {
            ui.add_space(num(&node["top"], 60.0));
            ui.vertical_centered(|ui| {
                label(ui, &text(&node["title"]), font(16.0), cx.theme.text, 1);
                ui::paragraph(ui, &text(&node["text"]), 13.0, cx.theme.soft);
            });
        }
        "bar" => {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            crate::icons::icon(ui.painter(), &text(&node["icon"]), pos2(line.left() + 9.0, line.center().y), 15.0, alpha(tint, o));
            ui.painter().text(pos2(line.left() + 26.0, line.center().y), Align2::LEFT_CENTER, text(&node["label"]), font(13.5), alpha(tint, o));
            let track = Rect::from_min_max(pos2(line.left() + 130.0, line.center().y - 5.0), pos2(line.right() - 44.0, line.center().y + 5.0));
            ui.painter().rect_filled(track, 5.0, alpha(cx.theme.text, 0.07 * o));
            let share = num(&node["share"], 0.0).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(track.min, vec2((track.width() * share).max(10.0), 10.0));
            ui.painter().rect_filled(fill.expand(2.0).translate(vec2(0.0, 2.0)), 7.0, alpha(tint, 0.22 * o));
            ui.painter().rect_filled(fill, 5.0, alpha(tint, o));
            let count = node["count"].as_i64().map(|n| n.to_string()).unwrap_or_else(|| text(&node["count"]));
            paint_text(ui.painter(), pos2(line.right() - 2.0, line.center().y), Align2::RIGHT_CENTER, &count, font(13.5), alpha(cx.theme.text, o), 1);
        }
        "chart" => {
            let plot = ui.available_rect_before_wrap().shrink2(vec2(0.0, 4.0));
            let values: Vec<f64> = list(&node["values"]).iter().filter_map(|v| v.as_f64()).collect();
            curve(ui.painter(), plot, &values, tint, 2.4, o);
            if ui.interact(plot, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                d.fire(node);
            }
        }
        "plot" => plot(cx, ui, id, node),
        "scroll" => {
            let mut area = egui::ScrollArea::vertical().id_salt(id);
            if node["reserve"].is_number() {
                let height = (ui.available_height() - num(&node["reserve"], 0.0)).max(num(&node["min"], 40.0));
                area = area.max_height(height).min_scrolled_height(height);
            }
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = num(&node["gap"], 2.0);
                items(cx, ui, d, id, &node["items"]);
            });
        }
        "hscroll" => {
            egui::ScrollArea::horizontal().id_salt(id).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = num(&node["gap"], 8.0);
                    ui.add_space(2.0);
                    items(cx, ui, d, id, &node["items"]);
                });
            });
        }
        "hbox" => {
            let gap = num(&node["gap"], 8.0);
            if node["wrap"] == true {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap.min(6.0), 6.0);
                    items(cx, ui, d, id, &node["items"]);
                });
            } else if node["right"].is_array() || node["h"].is_number() {
                // A line with a fixed height: what is at the left and what is at the right
                // share one middle line, whatever their own heights are.
                let height = num(&node["h"], 34.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_height(height);
                    ui.spacing_mut().item_spacing.x = gap;
                    items(cx, ui, d, id, &node["items"]);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        items(cx, ui, d, id.with("right"), &node["right"]);
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    items(cx, ui, d, id, &node["items"]);
                });
            }
        }
        "columns" => {
            let cells = list(&node["items"]);
            ui.columns(cells.len().max(1), |cols| {
                for (i, cell) in cells.iter().enumerate() {
                    item(cx, &mut cols[i], d, id.with(i), cell);
                }
            });
        }
        "indent" => {
            ui.indent(id, |ui| items(cx, ui, d, id, &node["items"]));
        }
        "button" => {
            let enabled = node["enabled"] != false;
            let clicked = if node["wide"] == true {
                ui::wide_button(cx, ui, &name, &text(&node["icon"]), &text(&node["text"]), tint, enabled)
            } else {
                ui::button(cx, ui, &name, &text(&node["icon"]), &text(&node["text"]), node["color"].is_array().then_some(tint), enabled, node["small"] == true)
            };
            if clicked {
                d.fire(node);
            }
        }
        "segments" => {
            let key = text(&node["bind"]);
            let options: Vec<String> = list(&node["options"]).iter().map(text).collect();
            let options: Vec<&str> = options.iter().map(|s| s.as_str()).collect();
            let before = d.st.get(&key).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let mut chosen = before.min(options.len().saturating_sub(1));
            ui::segments(cx, ui, &key, &options, &mut chosen, tint);
            if chosen != before {
                d.st.insert(key, chosen.into());
            }
        }
        "search" => {
            let key = text(&node["bind"]);
            let before = d.st.get(&key).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut value = before.clone();
            ui::search(cx, ui, &key, &mut value);
            if value != before {
                d.st.insert(key, value.into());
            }
        }
        "field" => {
            let key = text(&node["bind"]);
            let original = node["original"].as_str();
            let before = d.st.get(&key).and_then(|v| v.as_str()).or(original).unwrap_or("").to_string();
            let mut value = before.clone();
            let rows = node["rows"].as_u64().unwrap_or(1) as usize;
            let response = field(cx, ui, &key, &text(&node["label"]), &mut value, rows, node["secret"] == true, &text(&node["hint"]));
            match original {
                // A field that is saved on its own: Return or leaving the field commits it.
                Some(original) => {
                    let changed = value != original;
                    if changed && response.lost_focus() && node["commit"].is_array() {
                        d.st.insert(key, value.into());
                        d.out.push(node["commit"].clone());
                    } else if changed || response.has_focus() {
                        d.st.insert(key, value.into());
                    } else {
                        d.st.remove(&key);
                    }
                }
                None if value != before => {
                    d.st.insert(key, value.into());
                }
                None => {}
            }
        }
        "editor" => {
            // A big monospaced text area in a soft well; it fills the room that is left.
            let key = text(&node["bind"]);
            let before = d.st.get(&key).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut value = before.clone();
            let height = (ui.available_height() - num(&node["reserve"], 56.0)).max(80.0);
            let radius = num(&node["radius"], 14.0) as u8;
            egui::Frame::new().fill(cx.theme.well).stroke(Stroke::new(1.0, cx.theme.line)).corner_radius(egui::CornerRadius::same(radius)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.set_min_height(height - 20.0);
                egui::ScrollArea::vertical().id_salt(id).max_height(height - 20.0).stick_to_bottom(node["stick"] == true).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut value).id_salt(&key).desired_width(f32::INFINITY).desired_rows(node["rows"].as_u64().unwrap_or(8) as usize).font(mono(12.5)).text_color(cx.theme.text));
                });
                let hint = &node["placeholder"];
                if value.is_empty() && hint.is_object() {
                    let c = pos2(area.center().x, area.top() + height / 2.0 - 20.0);
                    crate::icons::icon(ui.painter(), &text(&hint["icon"]), c - vec2(0.0, 30.0), 34.0, cx.theme.faint);
                    paint_text(ui.painter(), c, Align2::CENTER_TOP, &text(&hint["title"]), font(16.0), cx.theme.soft, 1);
                    ui.painter().text(c + vec2(0.0, 24.0), Align2::CENTER_TOP, text(&hint["text"]), font(13.0), cx.theme.faint);
                }
            });
            if value != before {
                d.st.insert(key, value.into());
            }
        }
        "well" => {
            egui::Frame::new().fill(cx.theme.well).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                if node["items"].is_array() {
                    ui.set_width(ui.available_width());
                    items(cx, ui, d, id.with("well"), &node["items"]);
                } else {
                    ui.add(egui::Label::new(egui::RichText::new(text(&node["text"])).font(mono(11.5)).color(cx.theme.text)).wrap());
                }
            });
        }
        "date" => date(cx, ui, d, node),
        "toggle" => {
            if let Some(key) = node["bind"].as_str() {
                let mut on = d.st.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
                if ui::toggle(cx, ui, key, &mut on, tint).clicked() {
                    d.st.insert(key.to_string(), on.into());
                }
            } else {
                let mut on = node["value"] == true;
                if ui::toggle(cx, ui, &name, &mut on, tint).clicked() {
                    d.fire(node);
                }
            }
        }
        "slider" => {
            let key = text(&node["bind"]);
            let before = d.st.get(&key).and_then(|v| v.as_f64()).unwrap_or(node["otherwise"].as_f64().unwrap_or(0.5));
            let mut value = before;
            ui::slider(cx, ui, &key, &text(&node["label"]), &mut value, tint, node["rainbow"] == true);
            if (value - before).abs() > 1e-9 {
                d.st.insert(key, value.into());
            }
        }
        "swatches" => {
            let key = text(&node["bind"]);
            let options: Vec<(String, Vec<egui::Color32>)> = list(&node["options"]).iter().map(|o| (text(&o["name"]), list(&o["colors"]).iter().map(|c| color(c, cx.theme.accent)).collect())).collect();
            let chosen = d.st.get(&key).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(i) = ui::swatches(cx, ui, &key, &options, chosen, tint) {
                d.st.insert(key, i.into());
            }
        }
        "tick" => {
            if ui::tick(cx, ui, node["value"] == true, tint).clicked() {
                d.fire(node);
            }
        }
        "chip" => {
            let response = chip(ui, &text(&node["icon"]), &text(&node["text"]), color(&node["color"], cx.theme.soft), node["strong"] == true);
            if node["on"].is_array() && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                d.fire(node);
            }
        }
        "stage" => {
            let response = stage_chip(cx, ui, &text(&node["stage"]), node["strong"] == true);
            if node["on"].is_array() && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                d.fire(node);
            }
        }
        "pill" => {
            // A glass capsule that fills with its colour when chosen.
            let on = node["selected"] == true;
            let caption = text(&node["text"]);
            let width = ui.painter().layout_no_wrap(caption.clone(), font(13.0), Color32::WHITE).size().x + 46.0;
            let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
            let (response, r) = cx.bubble(ui, id, rect, 18.0, on.then_some((tint, cx.theme.pill_tint)), 1.0);
            crate::icons::icon(ui.painter(), &text(&node["icon"]), pos2(r.left() + 21.0, r.center().y), 15.0, alpha(if on { Color32::WHITE } else { tint }, o));
            paint_text(ui.painter(), pos2(r.left() + 35.0, r.center().y), Align2::LEFT_CENTER, &caption, font(13.0), alpha(if on { Color32::WHITE } else { cx.theme.text }, o), if on { 1 } else { 0 });
            if response.clicked() {
                d.fire(node);
            }
        }
        "tag" => {
            let (tag, _) = ui.allocate_exact_size(vec2(22.0, 18.0), Sense::hover());
            ui.painter().rect_filled(tag, 5.0, alpha(tint, o));
            ui.painter().text(tag.center(), Align2::CENTER_CENTER, text(&node["text"]), mono(10.5), Color32::WHITE);
        }
        "head" => {
            // The top of a card-like panel: a badge, a name, a line under it, a chip at the right.
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
            badge(ui, Rect::from_min_size(head.min + vec2(0.0, 2.0), vec2(38.0, 38.0)), &text(&node["icon"]), tint, 19.0);
            paint_text(ui.painter(), head.min + vec2(50.0, 2.0), Align2::LEFT_TOP, &text(&node["title"]), font(15.0), alpha(cx.theme.text, o), 1);
            ui.painter().text(head.min + vec2(50.0, 24.0), Align2::LEFT_TOP, text(&node["sub"]), font(11.5), alpha(cx.theme.soft, o));
            if let Some(sign) = node["mark"].as_str() {
                let width = ui.painter().layout_no_wrap(text(&node["title"]), ui::weighted_font(15.0, 1), Color32::WHITE).size().x;
                crate::icons::icon(ui.painter(), sign, head.min + vec2(50.0 + width + 11.0, 11.0), 12.0, alpha(cx.theme.soft, o));
            }
            let mark = &node["chip"];
            if mark.is_object() {
                let spot = Rect::from_min_max(pos2(head.right() - 78.0, head.top() + 8.0), head.right_bottom());
                ui::place(ui, spot, egui::Layout::default(), |ui| chip(ui, &text(&mark["icon"]), &text(&mark["text"]), color(&mark["color"], cx.theme.soft), false));
            }
        }
        "row" => row(cx, ui, d, id, node),
        "grid" => grid(cx, ui, d, id, node),
        "conveyor" => conveyor(cx, ui, id, node),
        _ => {}
    }
}

/// A line of a list: a mark at the left, a title with a quieter line under it, and details
/// at the right. The whole line is one click target.
fn bezier(p: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    pos2(w[0] * p[0].x + w[1] * p[1].x + w[2] * p[2].x + w[3] * p[3].x, w[0] * p[0].y + w[1] * p[1].y + w[2] * p[2].y + w[3] * p[3].y)
}

/// The path between two boxes: between the sides that face each other, or over the top
/// of everything ("over") for a long way back.
fn route(a: Rect, b: Rect, over: f32) -> [Pos2; 4] {
    if over > 0.0 {
        let (s, e) = (a.center_top(), b.center_top());
        let lift = vec2(0.0, -over * 4.0 / 3.0);
        return [s, s + lift, e + lift, e];
    }
    let delta = b.center() - a.center();
    if delta.x.abs() * 0.75 > delta.y.abs() {
        let (s, e) = if delta.x > 0.0 { (a.right_center(), b.left_center()) } else { (a.left_center(), b.right_center()) };
        let k = (e.x - s.x) * 0.5;
        [s, s + vec2(k, 0.0), e - vec2(k, 0.0), e]
    } else {
        let (s, e) = if delta.y > 0.0 { (a.center_bottom(), b.center_top()) } else { (a.center_top(), b.center_bottom()) };
        let k = (e.y - s.y) * 0.5;
        [s, s + vec2(0.0, k), e - vec2(0.0, k), e]
    }
}

/// The system map: glass boxes at places from 0 to 1, and lines between them with dots
/// that travel the way the data goes. A box under the pointer lights its own lines.
fn flow(cx: &mut Cx, root: &mut Ui, d: &mut Draw, id: Id, rect: Rect, node: &Value) {
    let boxes = list(&node["boxes"]);
    let size = vec2(num(&node["box_w"], 178.0), num(&node["box_h"], 60.0));
    let over = num(&node["over"], 34.0);
    let area = Rect::from_min_max(rect.min + vec2(size.x * 0.5 + 4.0, size.y * 0.5 + over + 8.0), rect.max - vec2(size.x * 0.5 + 4.0, size.y * 0.5 + 6.0));
    let o = cx.fade;
    let place = |b: &Value| {
        let grow = if b["big"] == true { vec2(14.0, 12.0) } else { vec2(0.0, 0.0) };
        Rect::from_center_size(pos2(area.left() + num(&b["x"], 0.5) * area.width(), area.top() + num(&b["y"], 0.5) * area.height()), size + grow)
    };
    let find = |name: &str| boxes.iter().find(|b| b["id"] == name);
    let pointer = root.input(|i| i.pointer.hover_pos());
    let hovered: Option<String> = pointer.and_then(|p| boxes.iter().find(|b| place(b).contains(p)).map(|b| text(&b["id"])));
    let painter = root.painter().with_clip_rect(rect.expand(8.0).intersect(cx.screen));
    let t = cx.now as f32;
    let plate = if root.visuals().dark_mode { Color32::from_gray(30) } else { Color32::from_gray(252) };

    let mut labels: Vec<(Pos2, String, Color32, f32)> = vec![];
    for (i, edge) in list(&node["edges"]).iter().enumerate() {
        let (Some(a), Some(b)) = (find(&text(&edge["from"])), find(&text(&edge["to"]))) else { continue };
        let lit = hovered.as_ref().is_none_or(|h| edge["from"] == h.as_str() || edge["to"] == h.as_str());
        let strength = root.ctx().animate_value_with_time(id.with(("edge", i)), if lit { 1.0 } else { 0.18 }, 0.2) * o;
        let points = route(place(a), place(b), if edge["over"] == true { over } else { 0.0 });
        let (from, to) = (color(&a["color"], cx.theme.accent), color(&b["color"], cx.theme.accent));
        // The line takes the colour of the box it leaves and turns into the colour of the box it enters.
        let steps = 28;
        let line: Vec<Pos2> = (0..=steps).map(|n| bezier(points, n as f32 / steps as f32)).collect();
        for n in 0..steps {
            let paint = from.lerp_to_gamma(to, (n as f32 + 0.5) / steps as f32);
            painter.line_segment([line[n], line[n + 1]], Stroke::new(6.0, alpha(paint, 0.10 * strength)));
            painter.line_segment([line[n], line[n + 1]], Stroke::new(1.6, alpha(paint, 0.62 * strength)));
        }
        // The head of the arrow.
        let (tip, back) = (points[3], bezier(points, 0.94));
        let along = (tip - back).normalized();
        let across = vec2(-along.y, along.x);
        painter.add(Shape::convex_polygon(vec![tip, tip - along * 9.0 + across * 4.5, tip - along * 9.0 - across * 4.5], alpha(to, 0.95 * strength), Stroke::NONE));
        // Dots that travel with the data; a line that answers has dots that travel back too.
        let dots = 3;
        for n in 0..dots {
            let at = (t * 0.22 + n as f32 / dots as f32 + i as f32 * 0.137) % 1.0;
            let fade = (at * (1.0 - at) * 4.0).min(1.0);
            let paint = from.lerp_to_gamma(to, at);
            painter.circle_filled(bezier(points, at), 5.5, alpha(paint, 0.22 * fade * strength));
            painter.circle_filled(bezier(points, at), 2.6, alpha(paint.lerp_to_gamma(Color32::WHITE, 0.35), fade * strength));
            if edge["both"] == true {
                let at = 1.0 - (t * 0.22 + (n as f32 + 0.5) / dots as f32 + i as f32 * 0.137) % 1.0;
                painter.circle_filled(bezier(points, at), 2.0, alpha(cx.theme.text, 0.55 * (at * (1.0 - at) * 4.0).min(1.0) * strength));
            }
        }
        let words = text(&edge["label"]);
        if !words.is_empty() {
            labels.push((bezier(points, num(&edge["at"], 0.5)), words, from.lerp_to_gamma(to, 0.5), strength));
        }
    }
    // The words of a line sit on a small plate so that a crossing line does not cut them.
    for (at, words, paint, strength) in labels {
        let galley = painter.layout_no_wrap(words.clone(), font(10.5), Color32::WHITE);
        let back = Rect::from_center_size(at, galley.size() + vec2(14.0, 6.0));
        painter.rect(back, 9.0, alpha(plate, 0.88 * strength), Stroke::new(1.0, alpha(paint, 0.35 * strength)), egui::StrokeKind::Inside);
        paint_text(&painter, at, Align2::CENTER_CENTER, &words, font(10.5), alpha(cx.theme.soft.lerp_to_gamma(cx.theme.text, 0.5), strength), 0);
    }

    for b in boxes {
        let name = text(&b["id"]);
        let spot = place(b);
        let paint = color(&b["color"], cx.theme.accent);
        let lit = hovered.as_ref().is_none_or(|h| *h == name || list(&node["edges"]).iter().any(|e| (e["from"] == h.as_str() && e["to"] == name.as_str()) || (e["to"] == h.as_str() && e["from"] == name.as_str())));
        let strength = root.ctx().animate_value_with_time(id.with(("box", &name)), if lit { 1.0 } else { 0.45 }, 0.2);
        let big = b["big"] == true;
        root.set_opacity(o * strength);
        let (response, drawn) = cx.bubble(root, id.with(&name), spot, 18.0, Some((paint, if big { 0.3 } else { 0.14 })), o * strength);
        let s = o * strength;
        let mark = Rect::from_center_size(pos2(drawn.left() + 14.0 + 17.0, drawn.center().y), vec2(34.0, 34.0));
        badge(root, mark, &text(&b["icon"]), paint, 11.0);
        let left = mark.right() + 10.0;
        let clipped = painter.with_clip_rect(drawn.shrink2(vec2(8.0, 0.0)));
        let title = paint_text(&clipped, pos2(left, drawn.center().y - 9.0), Align2::LEFT_CENTER, &text(&b["title"]), font(if big { 14.0 } else { 13.0 }), alpha(cx.theme.text, s), 1);
        if let Some(sign) = b["mark"].as_str() {
            crate::icons::icon(&clipped, sign, pos2(title.right() + 9.0, title.center().y), 11.0, alpha(cx.theme.soft, s));
        }
        clipped.text(pos2(left, drawn.center().y + 9.0), Align2::LEFT_CENTER, text(&b["sub"]), font(11.0), alpha(cx.theme.soft, s));
        let about = text(&b["about"]);
        let response = if about.is_empty() { response } else { response.on_hover_text(about) };
        if response.clicked() && b["on"].is_array() {
            d.out.push(b["on"].clone());
        }
    }
    root.set_opacity(1.0);
    root.ctx().request_repaint();
}

/// A date: a field to type it (YYYY-MM-DD) with a calendar that opens under it.
/// The open month is kept beside the value, in "<bind>.month"; no key means closed.
fn date(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, node: &Value) {
    use chrono::{Datelike, NaiveDate};
    let key = text(&node["bind"]);
    let month_key = format!("{key}.month");
    let tint = color(&node["color"], cx.theme.accent);
    let o = ui.opacity();
    let before = d.st.get(&key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut value = before.clone();
    let today = chrono::Local::now().date_naive();
    let chosen = NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok();
    let open = d.st.get(&month_key).and_then(|v| v.as_str()).and_then(|m| NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").ok());

    ui.spacing_mut().item_spacing.y = 4.0;
    let title = text(&node["label"]);
    if !title.is_empty() {
        label(ui, &title, font(11.5), cx.theme.soft, 0);
    }
    let mut toggle = false;
    let border = if open.is_some() { alpha(tint, 0.8) } else { cx.theme.line };
    egui::Frame::new().fill(cx.theme.well).stroke(Stroke::new(1.0, border)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(11, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 36.0).max(40.0);
            let edit = egui::TextEdit::singleline(&mut value).hint_text(egui::RichText::new("no date").color(cx.theme.faint));
            ui.add(edit.id_salt(&key).desired_width(width).font(font(13.5)).text_color(cx.theme.text));
            let (spot, response) = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::click());
            let paint = if open.is_some() || response.hovered() { tint } else { cx.theme.soft };
            crate::icons::icon(ui.painter(), "calendar", spot.center(), 15.0, alpha(paint, o));
            toggle = response.on_hover_text("Pick a day").clicked();
        });
    });
    if toggle {
        match open {
            Some(_) => {
                d.st.remove(&month_key);
            }
            None => {
                d.st.insert(month_key.clone(), chosen.unwrap_or(today).format("%Y-%m").to_string().into());
            }
        }
    }
    if let Some(first) = open.filter(|_| !toggle) {
        let mut picked: Option<String> = None;
        let mut turn = 0;
        egui::Frame::new().fill(cx.theme.well).stroke(Stroke::new(1.0, cx.theme.line)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            let width = ui.available_width();
            // The month and the arrows that turn it.
            let (head, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
            paint_text(ui.painter(), head.center(), Align2::CENTER_CENTER, &first.format(if width < 200.0 { "%b %Y" } else { "%B %Y" }).to_string(), font(12.5), alpha(cx.theme.text, o), 1);
            for (side, step) in [(head.left() + 12.0, -1), (head.right() - 12.0, 1)] {
                let spot = Rect::from_center_size(pos2(side, head.center().y), vec2(24.0, 24.0));
                let response = ui.interact(spot, ui.id().with((&key, "turn", step)), Sense::click());
                let paint = if response.hovered() { tint } else { cx.theme.soft };
                paint_text(ui.painter(), spot.center(), Align2::CENTER_CENTER, if step < 0 { "‹" } else { "›" }, font(17.0), alpha(paint, o), 1);
                if response.clicked() {
                    turn = step;
                }
            }
            let cell = vec2((width / 7.0).floor(), 24.0);
            let (names, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
            for (i, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
                paint_text(ui.painter(), pos2(names.left() + cell.x * (i as f32 + 0.5), names.center().y), Align2::CENTER_CENTER, name, font(10.0), alpha(cx.theme.faint, o), 0);
            }
            let lead = first.weekday().num_days_from_monday() as i64;
            let next = if first.month() == 12 { NaiveDate::from_ymd_opt(first.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1) }.unwrap_or(first);
            let days = (next - first).num_days();
            let weeks = ((lead + days) as f32 / 7.0).ceil() as i64;
            let (grid, _) = ui.allocate_exact_size(vec2(width, cell.y * weeks as f32), Sense::hover());
            for n in 0..days {
                let day = first + chrono::Duration::days(n);
                let slot = lead + n;
                let spot = Rect::from_min_size(grid.min + vec2(cell.x * (slot % 7) as f32, cell.y * (slot / 7) as f32), cell);
                let response = ui.interact(spot, ui.id().with((&key, "day", n)), Sense::click());
                let round = Rect::from_center_size(spot.center(), vec2(cell.x.min(26.0) - 2.0, cell.y - 2.0));
                let is_chosen = chosen == Some(day);
                if is_chosen {
                    ui.painter().rect_filled(round, 8.0, alpha(tint, o));
                } else if response.hovered() {
                    ui.painter().rect_filled(round, 8.0, alpha(tint, 0.22 * o));
                } else if day == today {
                    ui.painter().rect_stroke(round, 8.0, Stroke::new(1.0, alpha(tint, 0.9 * o)), egui::StrokeKind::Inside);
                }
                let paint = if is_chosen { Color32::WHITE } else if slot % 7 >= 5 { cx.theme.soft } else { cx.theme.text };
                paint_text(ui.painter(), spot.center(), Align2::CENTER_CENTER, &(n + 1).to_string(), font(11.5), alpha(paint, o), if is_chosen || day == today { 1 } else { 0 });
                if response.clicked() {
                    picked = Some(day.format("%Y-%m-%d").to_string());
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if chip(ui, "", "Today", tint, false).clicked() {
                    picked = Some(today.format("%Y-%m-%d").to_string());
                }
                if !before.is_empty() && chip(ui, "", "No date", cx.theme.soft, false).clicked() {
                    picked = Some(String::new());
                }
            });
        });
        if let Some(day) = picked {
            value = day;
            d.st.remove(&month_key);
        } else if turn != 0 {
            let (y, m) = (first.year(), first.month() as i32 + turn);
            let (y, m) = if m < 1 { (y - 1, 12) } else if m > 12 { (y + 1, 1) } else { (y, m) };
            d.st.insert(month_key, format!("{y}-{m:02}").into());
        }
    }
    ui.add_space(6.0);
    if value != before {
        d.st.insert(key, value.into());
    }
}

fn row(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, id: Id, node: &Value) {
    let height = num(&node["h"], 44.0);
    let strength = num(&node["selected_alpha"], 1.0);
    let selected = node["selected"].is_array().then(|| alpha(color(&node["selected"], cx.theme.accent), strength));
    let solid = selected.is_some() && strength > 0.9;
    let stage = text(&node["stage"]);
    let response = ui::row(cx, ui, id, height, selected, |ui, rect| {
        let o = ui.opacity();
        let paint = if solid { Color32::WHITE } else { cx.theme.text };
        if node["well"] == true {
            ui.painter().rect_filled(rect, 12.0, alpha(cx.theme.text, 0.045 * o));
        }
        let lead = &node["lead"];
        let tint = color(&lead["color"], cx.theme.accent);
        let y = rect.center().y;
        let left = match lead["kind"].as_str().unwrap_or("") {
            "ring" => {
                ui.painter().circle_stroke(pos2(rect.left() + 15.0, y), 6.0, Stroke::new(1.4, alpha(tint, o)));
                32.0
            }
            "dot" => {
                ui.painter().circle_filled(pos2(rect.left() + 15.0, y), 7.0, alpha(tint, 0.22 * o));
                ui.painter().circle_filled(pos2(rect.left() + 15.0, y), 3.6, alpha(tint, o));
                32.0
            }
            "disc" => {
                let c = pos2(rect.left() + 28.0, y);
                ui.painter().circle_filled(c, 15.0, alpha(tint, o));
                paint_text(ui.painter(), c, Align2::CENTER_CENTER, &text(&lead["text"]), font(11.0), alpha(Color32::WHITE, o), 1);
                56.0
            }
            "icon" => {
                crate::icons::icon(ui.painter(), &text(&lead["icon"]), pos2(rect.left() + 20.0, y), 16.0, alpha(if solid { Color32::WHITE } else { tint }, o));
                38.0
            }
            "arrow" => {
                // A chevron that turns down when the item is open.
                let c = pos2(rect.left() + 18.0, y);
                let turn = ui.ctx().animate_bool_with_time(id.with("turn"), lead["open"] == true, 0.2) * std::f32::consts::FRAC_PI_2;
                let (s, k) = turn.sin_cos();
                let pts = [(-2.5_f32, -5.0_f32), (2.5, 0.0), (-2.5, 5.0)].map(|(x, y)| pos2(c.x + x * k - y * s, c.y + x * s + y * k));
                ui.painter().add(Shape::line(pts.to_vec(), Stroke::new(1.8, alpha(tint, o))));
                34.0
            }
            _ => 14.0,
        };
        let wide = rect.width() > 560.0;
        let far = text(&node["far"]);
        let extra = &node["extra"];
        let right = text(&node["right"]);
        let mut edge = rect.right() - 8.0;
        if !stage.is_empty() {
            let spot = Rect::from_min_max(pos2(rect.right() - 122.0, y - 12.0), rect.right_bottom());
            ui::place(ui, spot, egui::Layout::default(), |ui| stage_chip(cx, ui, &stage, false));
            edge = rect.right() - 132.0;
        }
        if !right.is_empty() {
            let drawn = ui.painter().text(pos2(edge, y), Align2::RIGHT_CENTER, &right, font(11.5), alpha(if solid { paint } else { color(&node["right_color"], cx.theme.soft) }, o));
            edge = drawn.left() - 10.0;
        }
        if wide && !far.is_empty() {
            let drawn = ui.painter().text(pos2(edge - 8.0, y), Align2::RIGHT_CENTER, &far, font(11.5), alpha(cx.theme.faint, o));
            edge = drawn.left() - 10.0;
        }
        if wide && (extra.is_object() || !far.is_empty()) {
            // A fixed column, so the details line up from row to row.
            edge = rect.right() - 304.0 - 16.0;
            if extra.is_object() {
                let paint = color(&extra["color"], cx.theme.soft);
                crate::icons::icon(ui.painter(), &text(&extra["icon"]), pos2(rect.right() - 304.0, y), 13.0, alpha(paint, o * 0.8));
                ui.painter().text(pos2(rect.right() - 292.0, y), Align2::LEFT_CENTER, text(&extra["text"]), font(11.5), alpha(paint, o * 0.8));
            }
        }
        let clipped = ui.painter().with_clip_rect(Rect::from_min_max(rect.min, pos2(edge, rect.bottom())).intersect(ui.clip_rect()));
        let size = num(&node["size"], 13.5);
        let weight = if node["bold"] == true || solid { 1 } else { 0 };
        let sub = text(&node["sub"]);
        let name = if sub.is_empty() {
            paint_text(&clipped, pos2(rect.left() + left, y), Align2::LEFT_CENTER, &text(&node["title"]), font(size), alpha(paint, o), weight)
        } else {
            let name = paint_text(&clipped, pos2(rect.left() + left, rect.top() + height * 0.14), Align2::LEFT_TOP, &text(&node["title"]), font(size), alpha(paint, o), weight);
            clipped.text(pos2(rect.left() + left, rect.top() + height * 0.56), Align2::LEFT_TOP, sub, font(size - 2.0), if solid { alpha(paint, o * 0.85) } else { alpha(cx.theme.soft, o) });
            name
        };
        // A small sign right after the title, like the lock of a private repository.
        if let Some(mark) = node["mark"].as_str() {
            crate::icons::icon(&clipped, mark, pos2(name.right() + 11.0, name.center().y), 12.0, alpha(color(&node["mark_color"], cx.theme.soft), o));
        }
    });
    if response.clicked() {
        d.fire(node);
    }
}

/// A grid of glass tiles that fills the width; only the visible rows are drawn.
fn grid(cx: &mut Cx, ui: &mut Ui, d: &mut Draw, id: Id, node: &Value) {
    let tile = nums(&node["tile"], [236.0, 136.0, 14.0]);
    let tiles = list(&node["tiles"]);
    let total = ui.available_width();
    let columns = (((total + tile[2]) / (tile[0] + tile[2])).floor() as usize).max(1);
    let width = (total - tile[2] * (columns as f32 - 1.0)) / columns as f32;
    let rows = tiles.len().div_ceil(columns);
    let pitch = tile[1] + tile[2] - ui.spacing().item_spacing.y;
    egui::ScrollArea::vertical().id_salt(id).show_rows(ui, pitch, rows, |ui, range| {
        for row in range {
            let (line, _) = ui.allocate_exact_size(vec2(total, pitch), Sense::hover());
            for col in 0..columns {
                let Some(t) = tiles.get(row * columns + col) else { break };
                let rect = Rect::from_min_size(pos2(line.left() + (width + tile[2]) * col as f32, line.top() + 4.0), vec2(width, tile[1]));
                if !ui.is_rect_visible(rect.expand(8.0)) {
                    continue;
                }
                let tint = color(&t["color"], cx.theme.accent);
                let (response, r) = cx.bubble(ui, id.with(text(&t["key"])), rect, cx.theme.bubble_radius, None, 1.0);
                let o = ui.opacity();
                badge(ui, Rect::from_min_size(r.left_top() + vec2(16.0, 16.0), vec2(32.0, 32.0)), &text(&t["icon"]), tint, 10.0);
                let mark = &t["chip"];
                if mark.is_object() {
                    let spot = Rect::from_min_max(pos2(r.right() - 84.0, r.top() + 20.0), pos2(r.right() - 12.0, r.top() + 46.0));
                    ui::place(ui, spot, egui::Layout::default(), |ui| chip(ui, &text(&mark["icon"]), &text(&mark["text"]), color(&mark["color"], cx.theme.soft), false));
                }
                let inner = ui.painter().with_clip_rect(r.shrink2(vec2(14.0, 6.0)).intersect(ui.clip_rect()));
                let galley = inner.layout(text(&t["title"]), font(14.0), alpha(cx.theme.text, o), r.width() - 32.0);
                let title_at = r.left_top() + vec2(16.0, 58.0);
                let titled = ui.painter().with_clip_rect(Rect::from_min_size(title_at, vec2(r.width() - 30.0, 38.0)).intersect(ui.clip_rect()));
                titled.galley(title_at, galley.clone(), cx.theme.text);
                titled.galley(title_at + vec2(0.45, 0.0), galley, cx.theme.text);
                inner.text(pos2(r.left() + 16.0, r.bottom() - 14.0), Align2::LEFT_BOTTOM, text(&t["sub"]), font(11.5), alpha(cx.theme.soft, o));
                if response.clicked() {
                    d.fire(t);
                }
            }
        }
    });
}

/// A large line chart with a scale, date labels and a reading under the pointer.
fn plot(cx: &mut Cx, ui: &mut Ui, id: Id, node: &Value) {
    let values: Vec<f64> = list(&node["values"]).iter().filter_map(|v| v.as_f64()).collect();
    let bars = node["bars"] == true;
    if values.len() < if bars { 1 } else { 2 } {
        return;
    }
    let tint = color(&node["color"], cx.theme.accent);
    let labels = list(&node["labels"]);
    let tips = list(&node["tips"]);
    let area = ui.available_rect_before_wrap();
    let plot = Rect::from_min_max(area.min + vec2(4.0, 8.0), area.max - vec2(46.0, 26.0));
    let o = ui.opacity();
    let top = values.iter().cloned().fold(1.0_f64, f64::max);
    for i in 0..=4 {
        let y = plot.bottom() - plot.height() * 0.94 * i as f32 / 4.0;
        ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, alpha(cx.theme.text, 0.07 * o)));
        ui.painter().text(pos2(plot.right() + 8.0, y), Align2::LEFT_CENTER, format!("{:.0}", top * i as f64 / 4.0), font(11.0), alpha(cx.theme.soft, o));
    }
    // The script says how much of the line is drawn yet.
    let reveal = num(&node["reveal"], 1.0).clamp(0.0, 1.0);
    let clip = Rect::from_min_max(plot.min - vec2(4.0, 8.0), pos2(plot.left() + plot.width() * reveal + 4.0, plot.bottom() + 2.0));
    let knots = if bars {
        // One bar for each value; `slots` keeps room for values that are still to come (the rest of today).
        let slots = (num(&node["slots"], 0.0) as usize).max(values.len());
        let step = plot.width() / slots as f32;
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        (0..values.len())
            .map(|i| {
                let x = plot.left() + step * (i as f32 + 0.5);
                let y = plot.bottom() - plot.height() * (values[i] / top) as f32 * 0.94;
                if values[i] > 0.0 {
                    let bar = Rect::from_min_max(pos2(x - (step * 0.32).min(11.0), y), pos2(x + (step * 0.32).min(11.0), plot.bottom()));
                    painter.rect_filled(bar, egui::CornerRadius { nw: 5, ne: 5, sw: 1, se: 1 }, alpha(tint, 0.85 * o));
                }
                pos2(x, y)
            })
            .collect()
    } else {
        curve(&ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())), plot, &values, tint, 3.0, o)
    };
    let every = node["every"].as_u64().map(|n| n.max(1) as usize).unwrap_or((values.len() / 6).max(1));
    for i in (0..values.len()).step_by(every) {
        ui.painter().text(pos2(knots[i].x, plot.bottom() + 8.0), Align2::CENTER_TOP, labels.get(i).map(text).unwrap_or_default(), font(11.0), alpha(cx.theme.soft, o));
    }
    let response = ui.interact(plot, id, Sense::hover());
    if let Some(p) = response.hover_pos() {
        // The value nearest to the pointer.
        let i = (0..knots.len()).min_by(|a, b| (knots[*a].x - p.x).abs().total_cmp(&(knots[*b].x - p.x).abs())).unwrap_or(0);
        let k = knots[i];
        ui.painter().line_segment([pos2(k.x, plot.top()), pos2(k.x, plot.bottom())], Stroke::new(1.0, alpha(cx.theme.text, 0.25)));
        ui.painter().circle_filled(k, 7.0, Color32::WHITE);
        ui.painter().circle_filled(k, 4.0, tint);
        let note = tips.get(i).map(text).unwrap_or_else(|| format!("{:.0}", values[i]));
        let width = ui.painter().layout_no_wrap(note.clone(), font(12.5), Color32::WHITE).size().x + 26.0;
        let x = (k.x - width / 2.0).clamp(plot.left(), plot.right() - width);
        let tip = Rect::from_min_size(pos2(x, (k.y - 46.0).max(plot.top())), vec2(width, 30.0));
        cx.glass(tip, 15.0, Some((tint, 0.35)), 1.0, 0.0, ui.clip_rect());
        paint_text(ui.painter(), tip.center(), Align2::CENTER_CENTER, &note, font(12.5), cx.theme.text, 1);
    }
}

/// A conveyor belt with a station for each stage of a publish, and a parcel that rides from
/// station to station as the real stages finish. The script names the stations
/// (`title`, `place`, `icon`, `state`: waiting, running, done, failed, skipped), says where the
/// parcel is (`current`) and whether the belt still runs (`moving`).
fn conveyor(cx: &mut Cx, ui: &mut Ui, id: Id, node: &Value) {
    let stations = list(&node["stations"]);
    let height = num(&node["h"], 190.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if stations.is_empty() {
        return;
    }
    let o = ui.opacity();
    let painter = ui.painter().clone();
    let tint = color(&node["color"], cx.theme.accent);
    let good = color(&node["good"], rgb([0.24, 0.80, 0.42]));
    let bad = color(&node["bad"], rgb([1.0, 0.36, 0.34]));
    let n = stations.len();
    let step = rect.width() / n as f32;
    let x_of = |i: f32| rect.left() + step * (i + 0.5);
    let belt_y = rect.top() + 78.0;
    let moving = node["moving"] == true;
    let t = cx.now as f32;

    // The belt: a soft track, the part behind the parcel in colour, rollers that turn while it runs.
    let current = num(&node["current"], 0.0).clamp(0.0, n as f32 - 1.0);
    let at = ui.ctx().animate_value_with_time(id.with("parcel"), current, 0.9);
    let track = Rect::from_min_max(pos2(x_of(0.0), belt_y - 5.0), pos2(x_of(n as f32 - 1.0), belt_y + 5.0));
    painter.rect_filled(track.expand2(vec2(6.0, 0.0)), 5.0, alpha(cx.theme.text, 0.08 * o));
    let behind = Rect::from_min_max(track.min, pos2(x_of(at), track.bottom()));
    painter.rect_filled(behind, 5.0, alpha(if node["failed"] == true { bad } else { good }, 0.75 * o));
    let spacing = 16.0;
    let shift = if moving { (t * 22.0) % spacing } else { 0.0 };
    let mut x = track.left() + shift;
    while x < track.right() {
        painter.line_segment([pos2(x, belt_y - 3.0), pos2(x - 4.0, belt_y + 3.0)], Stroke::new(1.2, alpha(cx.theme.text, 0.16 * o)));
        x += spacing;
    }

    for (i, station) in stations.iter().enumerate() {
        let c = pos2(x_of(i as f32), belt_y);
        let state = text(&station["state"]);
        let (ring, fill, mark) = match state.as_str() {
            "done" => (good, 0.9, "check"),
            "failed" => (bad, 0.9, "cross"),
            "running" => (tint, 0.28 + 0.14 * (t * 4.0).sin(), ""),
            "skipped" => (cx.theme.faint, 0.0, ""),
            _ => (cx.theme.soft, 0.0, ""),
        };
        if state == "running" {
            // A ring that breathes out from the station at work.
            let wave = (t * 1.3) % 1.0;
            painter.circle_stroke(c, 17.0 + 14.0 * wave, Stroke::new(1.6, alpha(tint, (1.0 - wave) * 0.6 * o)));
        }
        let base = if ui.visuals().dark_mode { Color32::from_gray(38) } else { Color32::from_gray(250) };
        painter.circle_filled(c, 17.0, alpha(base, o));
        painter.circle_filled(c, 17.0, alpha(ring, fill * o));
        painter.circle_stroke(c, 17.0, Stroke::new(1.6, alpha(ring, if state == "skipped" { 0.45 } else { 1.0 } * o)));
        let glyph = if mark.is_empty() { text(&station["icon"]) } else { mark.to_string() };
        let ink = if fill > 0.5 { Color32::WHITE } else if state == "running" { tint } else { ring };
        crate::icons::icon(&painter, &glyph, c, 15.0, alpha(ink, o));

        let strong = state == "running" || state == "failed";
        let name = if state == "skipped" { cx.theme.faint } else { cx.theme.text };
        paint_text(&painter, pos2(c.x, belt_y + 30.0), Align2::CENTER_TOP, &text(&station["title"]), font(13.0), alpha(name, o), if strong { 1 } else { 0 });
        painter.text(pos2(c.x, belt_y + 48.0), Align2::CENTER_TOP, text(&station["place"]), font(11.0), alpha(cx.theme.soft, o));
        // What the station says about itself, cut to its own column.
        let detail = text(&station["detail"]);
        if !detail.is_empty() {
            let column = Rect::from_min_max(pos2(c.x - step / 2.0 + 4.0, belt_y + 64.0), pos2(c.x + step / 2.0 - 4.0, rect.bottom()));
            let galley = painter.layout(detail, font(10.5), alpha(if state == "failed" { bad } else { cx.theme.faint }, o), column.width());
            let left = column.center().x - galley.size().x.min(column.width()) / 2.0;
            painter.with_clip_rect(column.intersect(ui.clip_rect())).galley(pos2(left, column.top()), galley, Color32::WHITE);
        }
    }

    // The parcel: a small box that rides above the belt and bobs while it travels.
    let travelling = (at - current).abs() > 0.01;
    let bob = if moving { (t * 6.0).sin() * if travelling { 2.5 } else { 1.0 } } else { 0.0 };
    let p = pos2(x_of(at), belt_y - 40.0 + bob);
    let body = Rect::from_center_size(p, vec2(30.0, 26.0));
    let paint = if node["failed"] == true { bad } else { tint };
    painter.rect_filled(body.translate(vec2(0.0, 3.0)).expand(2.0), 8.0, alpha(paint, 0.22 * o));
    painter.rect_filled(body, 7.0, alpha(paint, o));
    painter.line_segment([body.center_top(), body.center_bottom()], Stroke::new(2.0, alpha(Color32::WHITE, 0.55 * o)));
    painter.line_segment([pos2(body.left(), body.top() + 8.0), pos2(body.right(), body.top() + 8.0)], Stroke::new(1.2, alpha(Color32::WHITE, 0.4 * o)));
    painter.line_segment([pos2(p.x, body.bottom() + 3.0), pos2(p.x, belt_y - 18.0)], Stroke::new(1.0, alpha(paint, 0.35 * o)));
    if moving {
        ui.ctx().request_repaint();
    }
}

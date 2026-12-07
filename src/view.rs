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
        paint_text(ui.painter(), r.left_top() + vec2(18.0, 64.0), Align2::LEFT_TOP, &text(&node["value"]), ui::rounded(38.0), alpha(cx.theme.text, o), 2);
        ui.painter().text(r.left_top() + vec2(19.0, 112.0), Align2::LEFT_TOP, text(&node["label"]), font(13.5), alpha(cx.theme.text, o * 0.86));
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
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    items(cx, ui, d, id, &node["items"]);
                    if node["right"].is_array() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            items(cx, ui, d, id.with("right"), &node["right"]);
                        });
                    }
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
                ui::button(cx, ui, &name, &text(&node["icon"]), &text(&node["text"]), node["color"].is_array().then_some(tint), enabled)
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
        if sub.is_empty() {
            paint_text(&clipped, pos2(rect.left() + left, y), Align2::LEFT_CENTER, &text(&node["title"]), font(size), alpha(paint, o), weight);
        } else {
            paint_text(&clipped, pos2(rect.left() + left, rect.top() + height * 0.14), Align2::LEFT_TOP, &text(&node["title"]), font(size), alpha(paint, o), weight);
            clipped.text(pos2(rect.left() + left, rect.top() + height * 0.56), Align2::LEFT_TOP, sub, font(size - 2.0), if solid { alpha(paint, o * 0.85) } else { alpha(cx.theme.soft, o) });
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
    if values.len() < 2 {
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
    let knots = curve(&ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())), plot, &values, tint, 3.0, o);
    for i in (0..values.len()).step_by((values.len() / 6).max(1)) {
        ui.painter().text(pos2(knots[i].x, plot.bottom() + 8.0), Align2::CENTER_TOP, labels.get(i).map(text).unwrap_or_default(), font(11.0), alpha(cx.theme.soft, o));
    }
    let response = ui.interact(plot, id, Sense::hover());
    if let Some(p) = response.hover_pos() {
        let i = (((p.x - plot.left()) / plot.width()) * (values.len() - 1) as f32).round().clamp(0.0, (values.len() - 1) as f32) as usize;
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

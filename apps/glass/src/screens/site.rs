//! The site settings (content.toml) as a tree of fields. Every edit goes through the core's
//! `site::set`, which keeps the comments in the file and checks the result.

use crate::app::{Dash, Msg, SiteUi};
use crate::site;
use crate::ui::{self, Cx, alpha, field, font, header, label, paint_text, rect_of, rgb};
use bevy_egui::egui::{self, Align2, Color32, Id, Ui, pos2};
use serde_json::Value;

/// One change to write: the path and its new value.
type Edit = (String, Value);

fn title_of(item: &Value, index: usize) -> String {
    for key in ["title", "name", "label", "id", "slug"] {
        if let Some(s) = item[key].as_str().filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    format!("#{}", index + 1)
}

fn text_field(cx: &Cx, ui: &mut Ui, state: &mut SiteUi, name: &str, hint: &str, path: &str, current: String, parse: impl Fn(&str) -> Option<Value>, edit: &mut Option<Edit>) {
    let buffer = state.edits.entry(path.to_string()).or_insert_with(|| current.clone());
    let changed = *buffer != current;
    let title = match (hint.is_empty(), changed) {
        (_, true) => format!("{name}   · press Return to save"),
        (false, _) => format!("{name}   · {hint}"),
        _ => name.to_string(),
    };
    let rows = if current.len() > 90 { 3 } else { 1 };
    let response = field(cx, ui, path, &title, buffer, rows);
    let submit = response.lost_focus() && (rows == 1 || ui.input(|i| i.modifiers.command)) && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if changed && (submit || response.lost_focus()) {
        if let Some(value) = parse(buffer) {
            *edit = Some((path.to_string(), value));
        }
        state.edits.remove(path);
    } else if !changed && !response.has_focus() {
        state.edits.remove(path);
    }
}

fn node(cx: &Cx, ui: &mut Ui, state: &mut SiteUi, name: &str, path: &str, value: &Value, depth: usize, edit: &mut Option<Edit>) {
    match value {
        Value::Object(map) => {
            if depth > 0 && !name.is_empty() {
                label(ui, name, font(12.5), cx.theme.soft, 1);
            }
            for (key, child) in map {
                node(cx, ui, state, key, &format!("{path}.{key}"), child, depth + 1, edit);
            }
        }
        Value::Array(list) if list.iter().all(|v| v.is_string()) => {
            let joined = list.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ");
            text_field(cx, ui, state, name, "list, comma separated", path, joined, |s| Some(Value::Array(s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(|x| Value::String(x.to_string())).collect())), edit);
        }
        Value::Array(list) => {
            if depth > 0 {
                label(ui, &format!("{name} · {}", list.len()), font(12.5), cx.theme.soft, 1);
            }
            for (i, item) in list.iter().enumerate() {
                let item_path = format!("{path}[{i}]");
                let open = state.open.contains(&item_path);
                let response = ui::row(cx, ui, Id::new(("site-item", &item_path)), 38.0, None, |ui, rect| {
                    let o = ui.opacity();
                    ui.painter().rect_filled(rect, 12.0, alpha(cx.theme.text, 0.045 * o));
                    let c = pos2(rect.left() + 18.0, rect.center().y);
                    let turn = ui.ctx().animate_bool_with_time(Id::new(("turn", &item_path)), open, 0.2) * std::f32::consts::FRAC_PI_2;
                    let (s, k) = turn.sin_cos();
                    let pts = [(-2.5_f32, -5.0_f32), (2.5, 0.0), (-2.5, 5.0)].map(|(x, y)| pos2(c.x + x * k - y * s, c.y + x * s + y * k));
                    ui.painter().add(egui::Shape::line(pts.to_vec(), egui::Stroke::new(1.8, alpha(cx.theme.accent, o))));
                    paint_text(ui.painter(), pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, &title_of(item, i), font(13.5), alpha(cx.theme.text, o), 1);
                });
                if response.clicked() {
                    if open {
                        state.open.remove(&item_path);
                    } else {
                        state.open.insert(item_path.clone());
                    }
                }
                if open {
                    ui.indent(("in", &item_path), |ui| node(cx, ui, state, "", &item_path, item, depth + 1, edit));
                    ui.add_space(6.0);
                }
            }
        }
        Value::Bool(on) => {
            ui.horizontal(|ui| {
                let mut v = *on;
                if ui::toggle(cx, ui, path, &mut v, cx.theme.accent).clicked() {
                    *edit = Some((path.to_string(), Value::Bool(v)));
                }
                label(ui, name, font(13.5), cx.theme.text, 0);
            });
            ui.add_space(4.0);
        }
        Value::Number(n) => {
            text_field(cx, ui, state, name, "number", path, n.to_string(), |s| s.trim().parse::<i64>().map(Value::from).ok().or_else(|| s.trim().parse::<f64>().ok().map(Value::from)), edit);
        }
        Value::String(s) => text_field(cx, ui, state, name, "", path, s.clone(), |s| Some(Value::String(s.to_string())), edit),
        Value::Null => {}
    }
}

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let teal = rgb([0.16, 0.74, 0.76]);
    if dash.site.doc.is_none() && dash.site.error.is_none() {
        match site::SiteDoc::load(&dash.store.settings) {
            Ok(doc) => dash.site.doc = Some(doc),
            Err(e) => dash.site.error = Some(e),
        }
    }
    let mut check = false;
    let mut build = false;
    header(cx, root, rect_of(&layout["header"]), "Site", "vchudaev.dev settings. Saved to content.toml; nothing is committed.", |cx, ui| {
        build = ui::button(cx, ui, "build", "hammer", if dash.site.building { "Building…" } else { "Check + build" }, None, !dash.site.building);
        check = ui::button(cx, ui, "check", "seal", "Check", None, true);
    });

    let Some(json) = dash.site.doc.as_ref().map(|d| d.json.clone()) else {
        cx.panel(root, "values", rect_of(&layout["values"]).union(rect_of(&layout["sections"])), 20.0, |cx, ui| {
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                label(ui, "Could not read the site", font(16.0), cx.theme.text, 1);
                ui::paragraph(ui, dash.site.error.as_deref().unwrap_or(""), 13.0, cx.theme.soft);
            });
        });
        return;
    };
    let keys: Vec<String> = json.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    if !keys.contains(&dash.site.section) {
        dash.site.section = keys.first().cloned().unwrap_or_default();
    }

    cx.panel(root, "sections", rect_of(&layout["sections"]), 12.0, |cx, ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for key in &keys {
                let on = *key == dash.site.section;
                let response = ui::row(cx, ui, Id::new(("site-section", key)), 36.0, on.then_some(teal), |ui, rect| {
                    let o = ui.opacity();
                    let ink = if on { Color32::WHITE } else { cx.theme.text };
                    let mut name = key.clone();
                    name[..1].make_ascii_uppercase();
                    paint_text(ui.painter(), pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, &name, font(13.5), alpha(ink, o), if on { 1 } else { 0 });
                    if let Some(list) = json[key].as_array() {
                        ui.painter().text(pos2(rect.right() - 14.0, rect.center().y), Align2::RIGHT_CENTER, list.len().to_string(), font(11.0), alpha(ink, o * 0.6));
                    }
                });
                if response.clicked() {
                    dash.site.section = key.clone();
                }
            }
        });
    });

    let mut edit: Option<Edit> = None;
    let section = dash.site.section.clone();
    cx.panel(root, "values", rect_of(&layout["values"]), 22.0, |cx, ui| {
        let mut name = section.clone();
        if !name.is_empty() {
            name[..1].make_ascii_uppercase();
        }
        label(ui, &name, ui::rounded(20.0), cx.theme.text, 2);
        ui.add_space(4.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            node(cx, ui, &mut dash.site, &section, &section, &json[&section], 0, &mut edit);
            if !dash.site.report.is_empty() {
                ui.add_space(8.0);
                egui::Frame::new().fill(cx.theme.well).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&dash.site.report).font(ui::mono(11.5)).color(cx.theme.text)).wrap());
                });
            }
        });
    });

    if let Some((path, value)) = edit {
        let result = (|| {
            let doc = dash.site.doc.as_mut().ok_or("The site is not loaded.")?;
            site::set(&mut doc.json, &path, value)?;
            doc.save()?;
            Ok::<Vec<String>, String>(site::check(&dash.store.settings, &doc.json))
        })();
        match result {
            Ok(problems) => {
                dash.store.written.entry("site".into()).or_default().insert(site::CONTENT.into());
                if problems.is_empty() {
                    dash.toast(format!("Set {path}."), false);
                } else {
                    dash.toast(format!("Saved, but check this: {}", problems[0]), true);
                }
            }
            Err(e) => {
                dash.toast(e, true);
                dash.site.doc = None;
            }
        }
        dash.refresh_repos();
    }
    if check || build {
        let problems = dash.site.doc.as_ref().map(|d| site::check(&dash.store.settings, &d.json)).unwrap_or_default();
        dash.site.report = if problems.is_empty() { "The settings and pages look good.".to_string() } else { format!("Problems:\n- {}", problems.join("\n- ")) };
        if build {
            dash.site.building = true;
            let settings = dash.store.settings.clone();
            let tx = dash.tx.clone();
            let head = dash.site.report.clone();
            std::thread::spawn(move || {
                let tail = match site::build(&settings) {
                    Ok(log) => format!("The build passed.\n{log}"),
                    Err(e) => e,
                };
                let _ = tx.send(Msg::SiteBuilt(format!("{head}\n\n{tail}")));
            });
        }
    }
}

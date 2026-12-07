use crate::ai;
use crate::app::{Dash, Msg};
use crate::ui::{self, Cx, alpha, field, font, header, label, paint_text, rect_of, rgb, section_title};
use bevy_egui::egui::{self, Align2, Color32, Id, Ui, pos2};
use serde_json::Value;

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let orange = rgb([1.0, 0.6, 0.14]);
    let engine = ai::PROVIDERS.iter().find(|p| p.0 == dash.store.settings.provider).map(|p| p.1).unwrap_or("AI");
    header(cx, root, rect_of(&layout["header"]), "Compose", "The AI writes a file from your fact cards. Nothing is committed.", |cx, ui| {
        ui::button(cx, ui, "engine", "cpu", engine, None, true);
    });
    if dash.compose.target.is_empty() {
        dash.compose.target = dash.store.settings.targets.first().map(|t| t.id.clone()).unwrap_or_default();
    }

    let mut pick = None;
    cx.panel(root, "targets", rect_of(&layout["targets"]), 12.0, |cx, ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            section_title(cx, ui, "doc", "Targets", orange);
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for t in &dash.store.settings.targets {
                let on = t.id == dash.compose.target;
                let response = ui::row(cx, ui, Id::new(("target", &t.id)), 48.0, on.then_some(orange), |ui, rect| {
                    let o = ui.opacity();
                    let ink = if on { Color32::WHITE } else { cx.theme.text };
                    let icon_name = match t.repo.as_str() {
                        "site" => "globe",
                        "journey" => "envelope",
                        _ => "doc",
                    };
                    crate::icons::icon(ui.painter(), icon_name, pos2(rect.left() + 20.0, rect.center().y), 16.0, alpha(if on { Color32::WHITE } else { orange }, o));
                    let clipped = ui.painter().with_clip_rect(rect.shrink2(egui::vec2(8.0, 0.0)).intersect(ui.clip_rect()));
                    paint_text(&clipped, pos2(rect.left() + 38.0, rect.top() + 7.0), Align2::LEFT_TOP, &t.name, font(13.0), alpha(ink, o), if on { 1 } else { 0 });
                    clipped.text(pos2(rect.left() + 38.0, rect.top() + 27.0), Align2::LEFT_TOP, format!("{}/{}", t.repo, t.path), font(10.5), alpha(ink, o * 0.6));
                });
                if response.clicked() {
                    pick = Some(t.id.clone());
                }
            }
        });
    });
    if let Some(id) = pick {
        dash.compose.target = id;
        dash.compose.output.clear();
    }

    let mut compose = false;
    let mut save = false;
    cx.panel(root, "work", rect_of(&layout["work"]), 20.0, |cx, ui| {
        field(cx, ui, "need", "What do you need? (optional)", &mut dash.compose.need, 2);
        ui.horizontal(|ui| {
            ui::toggle(cx, ui, "private", &mut dash.compose.include_private, Color32::from_rgb(255, 90, 85));
            label(ui, "Include private cards", font(13.5), cx.theme.text, 0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                compose = ui::button(cx, ui, "compose", "wand", "Compose", Some(orange), !dash.compose.busy && !dash.compose.target.is_empty());
                if dash.compose.busy {
                    label(ui, &format!("Writing… {} s", (cx.now - dash.compose.started) as i64), font(13.0), cx.theme.soft, 0);
                }
            });
        });
        ui.add_space(4.0);
        let height = (ui.available_height() - 56.0).max(80.0);
        egui::Frame::new().fill(cx.theme.well).stroke(egui::Stroke::new(1.0, cx.theme.line)).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            let area = ui.available_rect_before_wrap();
            ui.set_min_height(height - 24.0);
            egui::ScrollArea::vertical().max_height(height - 24.0).stick_to_bottom(dash.compose.busy).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut dash.compose.output).id_salt("compose-out").desired_width(f32::INFINITY).desired_rows(12).font(ui::mono(12.5)).text_color(cx.theme.text));
            });
            if dash.compose.output.is_empty() && !dash.compose.busy {
                let c = pos2(area.center().x, area.top() + height / 2.0 - 20.0);
                crate::icons::icon(ui.painter(), "wand", c - egui::vec2(0.0, 30.0), 34.0, cx.theme.faint);
                paint_text(ui.painter(), c, Align2::CENTER_TOP, "Ready", font(16.0), cx.theme.soft, 1);
                ui.painter().text(c + egui::vec2(0.0, 24.0), Align2::CENTER_TOP, "Press Compose. You can edit the text before you save it.", font(13.0), cx.theme.faint);
            }
        });
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            save = ui::button(cx, ui, "save", "save", "Save to file", None, !dash.compose.output.is_empty() && !dash.compose.busy);
        });
    });

    let target = dash.store.settings.target(&dash.compose.target).cloned();
    if compose && let Some(t) = target.clone() {
        dash.store.reload_cards();
        let include_private = dash.compose.include_private || t.include_private;
        let current = dash.store.read_target(&t);
        let cards = dash.store.cards_for_prompt(include_private);
        let user = ai::user_prompt(&t, &dash.compose.need, current.as_deref(), &cards);
        let system = ai::system_prompt(&dash.store.settings.style_guide);
        let settings = dash.store.settings.clone();
        let tx = dash.tx.clone();
        dash.compose.busy = true;
        dash.compose.started = dash.now;
        dash.compose.output.clear();
        std::thread::spawn(move || {
            let live = tx.clone();
            let result = ai::complete(&settings, &system, &user, &mut |so_far| {
                let _ = live.send(Msg::ComposeDelta(so_far.to_string()));
            });
            let _ = tx.send(Msg::ComposeDone(result.map(|text| ai::strip_fences(&text))));
        });
    }
    if save && let Some(t) = target {
        let text = dash.compose.output.clone();
        let result = dash.store.write_target(&t, &text);
        dash.report(result, &format!("Wrote {}/{}.", t.repo, t.path));
        dash.refresh_repos();
    }
}

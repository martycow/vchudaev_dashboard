use super::theme::{self, alpha};
use super::{AppState, Section};
use crate::selfupdate;
use bevy_egui::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    theme::glass().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ui.set_width(ui.available_width());

        // Brand block.
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        let p = ui.painter();
        let t = state.now as f32;
        let shift = if state.store.settings.animations { 0.5 + 0.5 * (t * 0.5).sin() } else { 0.5 };
        theme::glow(p, rect, 16.0, theme::VIOLET, 1.2);
        theme::gradient_rect(p, rect, 16.0, theme::mix(theme::VIOLET, theme::BLUE, shift), theme::mix(theme::PINK, theme::ORANGE, shift));
        p.text(rect.left_center() + vec2(14.0, -11.0), Align2::LEFT_CENTER, "vchudaev.dev", FontId::proportional(19.0), Color32::WHITE);
        p.text(rect.left_center() + vec2(14.0, 13.0), Align2::LEFT_CENTER, "Dashboard", FontId::proportional(13.0), alpha(Color32::WHITE, 0.85));
        ui.add_space(10.0);

        let overdue = state.store.overdue().len();
        let pending = state.mail_state.pending.len();
        let unpublished = state.unpublished();
        for section in Section::ALL {
            let badge = match section {
                Section::Applications => overdue + pending,
                Section::Publish => unpublished,
                Section::Cards => 0,
                _ => 0,
            };
            if nav_item(ui, state, section, badge) {
                state.go(section);
            }
        }

        // Status lights at the bottom.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.label(
                RichText::new(format!("v{} · {} · Rust + Bevy", selfupdate::VERSION, selfupdate::BUILD_HASH))
                    .size(10.5)
                    .color(theme::FAINT),
            );
            ui.add_space(4.0);
            let bar = &state.store.settings.busy_bar;
            let bar_text = if !bar.enabled {
                "Busy Bar: off".to_string()
            } else if state.bar_status.starts_with("Shown") {
                "Busy Bar: in sync".to_string()
            } else if state.bar_status.is_empty() {
                "Busy Bar: waiting".to_string()
            } else {
                "Busy Bar: not reachable".to_string()
            };
            let bar_color = if !bar.enabled { theme::FAINT } else if state.bar_status.starts_with("Shown") { theme::GREEN } else { theme::ORANGE };
            status_light(ui, &bar_text, bar_color, false, state.now);
            let (text, color) = match &state.update {
                _ if state.update_busy => ("Updates: checking…".to_string(), theme::TEAL),
                Some(u) if u.available() => ("Update available".to_string(), theme::GREEN),
                Some(u) if u.error.is_some() => ("Updates: check failed".to_string(), theme::ORANGE),
                Some(u) if !u.has_remote => ("Updates: no remote yet".to_string(), theme::FAINT),
                Some(_) => ("App is up to date".to_string(), theme::GREEN),
                None => ("Updates: not checked".to_string(), theme::FAINT),
            };
            status_light(ui, &text, color, state.update_busy, state.now);
            let mail = &state.store.settings.mail;
            let (text, color) = if !mail.enabled {
                ("Mail: off".to_string(), theme::FAINT)
            } else if state.mail_busy {
                ("Mail: checking…".to_string(), theme::TEAL)
            } else if state.mail_report.as_ref().is_some_and(|r| r.error.is_some()) {
                ("Mail: error".to_string(), theme::RED)
            } else if state.mail_state.last_scan.is_empty() {
                ("Mail: not checked yet".to_string(), theme::FAINT)
            } else {
                (format!("Mail checked {}", state.mail_state.last_scan), theme::GREEN)
            };
            status_light(ui, &text, color, state.mail_busy, state.now);
        });
    });
}

fn status_light(ui: &mut Ui, text: &str, color: Color32, pulsing: bool, now: f64) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        let k = if pulsing { 0.5 + 0.5 * (now as f32 * 6.0).sin() } else { 1.0 };
        ui.painter().circle_filled(rect.center(), 5.5, alpha(color, 0.25 * k));
        ui.painter().circle_filled(rect.center(), 3.0, color);
        ui.label(RichText::new(text).size(11.5).color(theme::MUTED));
    });
}

fn nav_item(ui: &mut Ui, state: &AppState, section: Section, badge: usize) -> bool {
    let selected = state.section == section;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.22);
    let p = ui.painter();
    let color = section.color();
    if sel > 0.0 || hover > 0.0 {
        p.rect_filled(rect, 12.0, alpha(color, 0.06 * hover + 0.16 * sel));
        if sel > 0.0 {
            p.rect_stroke(rect, 12.0, Stroke::new(1.0, alpha(color, 0.5 * sel)), StrokeKind::Inside);
            // The marker grows from the middle when the section opens.
            let hgt = 20.0 * sel;
            let bar = Rect::from_center_size(pos2(rect.left() + 3.0, rect.center().y), vec2(3.5, hgt));
            p.rect_filled(bar, 2.0, color);
        }
    }
    let icon = Rect::from_center_size(pos2(rect.left() + 27.0 + 2.0 * hover, rect.center().y), vec2(26.0, 26.0));
    theme::paint_badge(p, icon, section.icon(), if selected { color } else { theme::mix(color, theme::INK, 0.45) });
    p.text(
        pos2(rect.left() + 50.0 + 2.0 * hover, rect.center().y),
        Align2::LEFT_CENTER,
        section.label(),
        FontId::proportional(14.5),
        if selected { Color32::WHITE } else { theme::mix(theme::MUTED, Color32::WHITE, hover) },
    );
    if badge > 0 {
        let text = badge.to_string();
        let w = 14.0 + 7.0 * text.len() as f32;
        let b = Rect::from_center_size(pos2(rect.right() - 10.0 - w / 2.0, rect.center().y), vec2(w, 19.0));
        theme::gradient_rect(p, b, 9.5, theme::PINK, theme::ORANGE);
        p.text(b.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

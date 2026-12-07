use super::curve;
use super::overview::stat;
use crate::app::Dash;
use crate::ui::{self, Cx, alpha, font, header, label, paint_text, rect_of, rgb, section_title};
use bevy_egui::egui::{self, Align2, Color32, Id, Sense, Ui, pos2, vec2};
use serde_json::{Value, json};

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let indigo = rgb([0.42, 0.4, 0.98]);
    let days = dash.report.days.clone();
    header(cx, root, rect_of(&layout["header"]), "Analytics", &format!("vchudaev.dev traffic from Cloudflare, {} days on record", days.len()), |cx, ui| {
        ui::segments(cx, ui, "metric", &["Visits", "Page views", "Requests"], &mut dash.analytics.metric, indigo);
    });
    let sum = |f: fn(&crate::analytics::Day) -> u64| days.iter().map(f).sum::<u64>();
    let group = |n: u64| {
        let s = n.to_string();
        let mut out = String::new();
        for (i, ch) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        out
    };
    let tiles = [
        json!(["Visits", group(sum(|d| d.visits)), "walk", [0.42, 0.4, 0.98]]),
        json!(["Page views", group(sum(|d| d.page_views)), "eye", [0.16, 0.74, 0.76]]),
        json!(["Requests", group(sum(|d| d.requests)), "bolt", [1.0, 0.33, 0.58]]),
        json!(["Visits today", group(days.last().map(|d| d.visits).unwrap_or(0)), "sun", [1.0, 0.6, 0.14]]),
    ];
    for (i, tile) in tiles.iter().enumerate() {
        let name = format!("stat.{i}");
        stat(cx, root, &name, rect_of(&layout[&name]), tile);
    }

    cx.panel(root, "chart", rect_of(&layout["chart"]), 22.0, |cx, ui| {
        let metric = dash.analytics.metric;
        let values: Vec<f64> = days.iter().map(|d| [d.visits, d.page_views, d.requests][metric] as f64).collect();
        section_title(cx, ui, "chart", "Daily", indigo);
        if values.len() < 2 {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                label(ui, "No data yet", font(16.0), cx.theme.text, 1);
                label(ui, "The main app fills this in when a Cloudflare token is set in its Settings.", font(13.0), cx.theme.soft, 0);
            });
            return;
        }
        let area = ui.available_rect_before_wrap();
        let plot = egui::Rect::from_min_max(area.min + vec2(4.0, 8.0), area.max - vec2(46.0, 26.0));
        let o = ui.opacity();
        let top = values.iter().cloned().fold(1.0_f64, f64::max);
        for i in 0..=4 {
            let y = plot.bottom() - plot.height() * 0.94 * i as f32 / 4.0;
            ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], egui::Stroke::new(1.0, alpha(cx.theme.text, 0.07 * o)));
            ui.painter().text(pos2(plot.right() + 8.0, y), Align2::LEFT_CENTER, format!("{:.0}", top * i as f64 / 4.0), font(11.0), alpha(cx.theme.soft, o * 0.66));
        }
        // The line draws itself from the left when the screen opens.
        let reveal = (cx.since / 0.9).clamp(0.0, 1.0);
        let reveal = 1.0 - (1.0 - reveal).powi(3);
        let clip = egui::Rect::from_min_max(plot.min - vec2(4.0, 8.0), pos2(plot.left() + plot.width() * reveal + 4.0, plot.bottom() + 2.0));
        let knots = curve(&ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())), plot, &values, indigo, 3.0, o);
        for i in (0..days.len()).step_by((days.len() / 6).max(1)) {
            ui.painter().text(pos2(knots[i].x, plot.bottom() + 8.0), Align2::CENTER_TOP, days[i].date.get(5..).unwrap_or(""), font(11.0), alpha(cx.theme.soft, o * 0.66));
        }
        let response = ui.interact(plot, Id::new("chart-hover"), Sense::hover());
        if let Some(p) = response.hover_pos() {
            let i = (((p.x - plot.left()) / plot.width()) * (values.len() - 1) as f32).round().clamp(0.0, (values.len() - 1) as f32) as usize;
            let k = knots[i];
            ui.painter().line_segment([pos2(k.x, plot.top()), pos2(k.x, plot.bottom())], egui::Stroke::new(1.0, alpha(cx.theme.text, 0.25)));
            ui.painter().circle_filled(k, 7.0, Color32::WHITE);
            ui.painter().circle_filled(k, 4.0, indigo);
            let note = format!("{}   {}", days[i].date, group(values[i] as u64));
            let width = ui.painter().layout_no_wrap(note.clone(), font(12.5), Color32::WHITE).size().x + 26.0;
            let x = (k.x - width / 2.0).clamp(plot.left(), plot.right() - width);
            let tip = egui::Rect::from_min_size(pos2(x, (k.y - 46.0).max(plot.top())), vec2(width, 30.0));
            cx.glass(tip, 15.0, Some((indigo, 0.35)), 1.0, 0.0, ui.clip_rect());
            paint_text(ui.painter(), tip.center(), Align2::CENTER_CENTER, &note, font(12.5), cx.theme.text, 1);
        }
    });
}

//! The deploy pipeline window: the 3D scene Bevy renders, with labels and a stage list on top.

use super::scene::{VIEW_H, VIEW_W};
use super::theme::{self, PX, alpha};
use super::{AppState, Msg};
use crate::deploy::{self, STAGES, StageState};
use bevy_egui::egui::{self, Align2, Color32, FontId, Order, Rect, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2};

impl AppState {
    /// Shows the pipeline animation with made-up timings. Nothing is committed or pushed.
    pub fn start_deploy_demo(&mut self) {
        self.deploy = Some(deploy::Run::new("site", true, self.now));
        self.spawn(|tx| deploy::demo(&|u| drop(tx.send(Msg::Deploy(u)))));
    }
}

fn state_color(s: StageState) -> Color32 {
    match s {
        StageState::Waiting => theme::FAINT,
        StageState::Running => theme::YELLOW,
        StageState::Done => theme::GREEN,
        StageState::Failed => theme::RED,
        StageState::Skipped => theme::GRAY,
    }
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(run) = state.deploy.as_ref().filter(|r| r.open) else { return };
    let Some(texture) = state.deploy_texture else { return };
    let now = state.now;
    let screen = ctx.content_rect();
    let appear = theme::ease_back(((now - run.started) / 0.35) as f32);
    let mut close = false;
    let mut hide = false;

    egui::Area::new("deploy".into()).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        // Dim the app behind with a checkerboard, the 16-bit kind of transparency.
        let (_, backdrop) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(screen, 0.0, alpha(theme::OUTLINE, 0.72));
        let _ = backdrop;

        let w = (screen.width() - 96.0).min(1040.0);
        let img_h = ((w - 36.0) * VIEW_H as f32 / VIEW_W as f32).min(screen.height() - 250.0);
        let img_w = img_h * VIEW_W as f32 / VIEW_H as f32;
        let h = img_h + 190.0;
        let rect = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - appear) * 40.0), vec2(w, h));
        let frame = theme::glass_tinted(theme::VIOLET).fill(theme::PANEL_DEEP);
        ui.painter().add(egui::Shape::Vec(frame.paint(rect)));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect.shrink(16.0)));
        let ui = &mut ui;

        ui.horizontal(|ui| {
            theme::icon_badge(ui, "🚀", theme::GREEN, 26.0);
            theme::heading(ui, &if run.demo { "Deploy pipeline · demo".to_string() } else { format!("Deploy pipeline · {}", crate::model::settings::repo_label(&run.kind)) });
            let elapsed = run.finished.unwrap_or(now) - run.started;
            theme::pill(ui, &clock(elapsed), theme::TEAL);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if run.finished.is_some() {
                    if theme::cta(ui, "Close", theme::GREEN, theme::TEAL).clicked() {
                        close = true;
                    }
                } else if ui.button("Hide, keep running").clicked() {
                    hide = true;
                }
            });
        });
        ui.add_space(4.0);

        // The scene.
        let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), img_h), Sense::hover());
        let view = Rect::from_center_size(slot.center(), vec2(img_w, img_h));
        let p = ui.painter().with_clip_rect(view);
        p.rect_filled(view, 0.0, Color32::from_rgb(12, 8, 30));
        p.image(texture, view, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        // Scanlines.
        let mut y = view.top();
        while y < view.bottom() {
            p.rect_filled(Rect::from_min_size(pos2(view.left(), y), vec2(view.width(), 1.0)), 0.0, alpha(Color32::BLACK, 0.16));
            y += 4.0;
        }
        for i in 0..6 {
            let Some((x, y)) = state.deploy_labels[i] else { continue };
            let at = pos2(view.left() + x * view.width(), view.top() + y * view.height());
            let c = state_color(run.states[i]);
            let font = theme::display_font(8.0);
            let text = STAGES[i].place.to_uppercase();
            let galley = p.layout_no_wrap(text.clone(), font.clone(), c);
            let tag = Rect::from_center_size(at, galley.size() + vec2(10.0, 8.0));
            p.rect_filled(tag, 0.0, alpha(theme::OUTLINE, 0.85));
            p.rect_stroke(tag, 0.0, Stroke::new(PX, c), StrokeKind::Inside);
            p.text(tag.center(), Align2::CENTER_CENTER, text, font, c);
        }
        if let Some(done) = run.finished {
            let k = theme::ease_back(((now - done) / 0.5) as f32);
            let (text, color) = if run.failed() { ("DEPLOY FAILED", theme::RED) } else if run.demo { ("STAGE CLEAR!", theme::YELLOW) } else { ("SITE IS LIVE!", theme::YELLOW) };
            let at = pos2(view.center().x, view.top() + 14.0 + 30.0 * k);
            let blink = ((now - done) * 3.0) as i64 % 2 == 0 || now - done > 2.0;
            if blink {
                theme::text_shadow(&p, at, Align2::CENTER_CENTER, text, theme::display_font(24.0), color);
            }
        }
        ui.painter().rect_stroke(view, 0.0, Stroke::new(PX, theme::OUTLINE), StrokeKind::Outside);

        // Stage strip.
        ui.add_space(8.0);
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        let cell_w = (strip.width() - 5.0 * 8.0) / 6.0;
        let p = ui.painter();
        for i in 0..6 {
            let cell = Rect::from_min_size(pos2(strip.left() + i as f32 * (cell_w + 8.0), strip.top()), vec2(cell_w, strip.height()));
            let s = run.states[i];
            let c = state_color(s);
            let pop = if s == StageState::Waiting { 0.0 } else { (1.0 - ((now - run.changed[i]) / 0.25) as f32).clamp(0.0, 1.0) };
            let cell = cell.translate(vec2(0.0, -(pop * 4.0 / PX).round() * PX));
            p.rect_filled(cell, 0.0, theme::mix(theme::PANEL, c, if s == StageState::Waiting { 0.0 } else { 0.16 }));
            p.rect_stroke(cell, 0.0, Stroke::new(PX, alpha(c, if s == StageState::Waiting { 0.4 } else { 1.0 })), StrokeKind::Inside);
            let icon = match s {
                StageState::Done => "✔",
                StageState::Failed => "✖",
                StageState::Skipped => "↩",
                StageState::Running => "⏰",
                StageState::Waiting => ["💻", "☁", "⚙", "📦", "🍓", "🌐"][i],
            };
            theme::paint_badge(p, Rect::from_min_size(cell.min + vec2(8.0, 8.0), vec2(20.0, 20.0)), icon, theme::mix(c, theme::OUTLINE, if s == StageState::Waiting { 0.5 } else { 0.0 }));
            p.text(cell.min + vec2(34.0, 12.0), Align2::LEFT_TOP, STAGES[i].title.to_uppercase(), theme::display_font(8.0), if s == StageState::Waiting { theme::MUTED } else { Color32::WHITE });
            let detail = if run.details[i].is_empty() { STAGES[i].about } else { run.details[i].as_str() };
            let galley = p.layout(detail.to_string(), FontId::proportional(11.0), if s == StageState::Waiting { theme::FAINT } else { theme::TEXT }, cell.width() - 16.0);
            p.with_clip_rect(cell.shrink(4.0)).galley(cell.min + vec2(8.0, 34.0), galley, theme::TEXT);
            if s == StageState::Running {
                let k = ((now * 1.5).fract()) as f32;
                theme::meter(p, Rect::from_min_size(pos2(cell.left() + 6.0, cell.bottom() - 10.0), vec2(cell.width() - 12.0, 6.0)), k, c);
            }
        }
        let note = if run.demo {
            "Demo: nothing is committed or pushed. A real run follows git, GitHub Actions, the deploy branch and the live site."
        } else {
            "Each stage is the real thing: git, gh run list, the deploy branch and a request to vchudaev.dev."
        };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(note).size(11.0).color(theme::FAINT));
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        hide = true;
    }
    if let Some(run) = state.deploy.as_mut() {
        if close || (hide && run.finished.is_some()) {
            state.deploy = None;
        } else if hide {
            run.open = false;
        }
    }
    ctx.request_repaint();
}

use super::theme::{self, alpha};
use super::{AppState, Section, pane, split};
use crate::model::applications::{STAGES, stage_label};
use crate::model::settings::{REPOS, repo_label};
use crate::model::today;
use bevy_egui::egui::{self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    hero(ui, state);
    ui.add_space(10.0);
    tiles(ui, state);
    ui.add_space(10.0);
    pipeline(ui, state);
    ui.add_space(10.0);
    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.25, 1.0], 10.0);
    pane(ui, cols[0], |ui| attention(ui, state));
    pane(ui, cols[1], |ui| side(ui, state));
}

fn hero(ui: &mut Ui, state: &mut AppState) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
    let p = ui.painter().clone();
    let t = if state.store.settings.animations { state.now as f32 } else { 0.0 };
    let k = 0.5 + 0.5 * (t * 0.35).sin();
    theme::glow(&p, rect, 22.0, theme::PINK, 1.0);
    theme::gradient_rect(&p, rect, 22.0, theme::mix(theme::VIOLET, theme::PINK, k * 0.6), theme::mix(theme::ORANGE, theme::PINK, 1.0 - k));
    // Slow rings in the corner give the banner some life.
    let clip = p.with_clip_rect(rect);
    for i in 0..4 {
        let r = 40.0 + i as f32 * 34.0 + 10.0 * (t * 0.6 + i as f32).sin();
        clip.circle_stroke(pos2(rect.right() - 70.0, rect.top() + 18.0), r, egui::Stroke::new(1.5, alpha(Color32::WHITE, 0.16 - i as f32 * 0.03)));
    }
    let hour = chrono::Local::now().format("%H").to_string().parse::<u32>().unwrap_or(12);
    let greeting = match hour {
        5..=11 => "Good morning, Slava",
        12..=17 => "Good afternoon, Slava",
        _ => "Good evening, Slava",
    };
    p.text(rect.left_top() + vec2(24.0, 22.0), Align2::LEFT_TOP, greeting, FontId::proportional(28.0), Color32::WHITE);
    let overdue = state.store.overdue().len();
    let pending = state.mail_state.pending.len();
    let line = if overdue + pending == 0 {
        "Nothing is waiting for you. A good day to add a fact card or polish a resume.".to_string()
    } else {
        let mut parts = vec![];
        if overdue > 0 {
            parts.push(format!("{overdue} follow-up{} due", if overdue == 1 { "" } else { "s" }));
        }
        if pending > 0 {
            parts.push(format!("{pending} mail update{} to review", if pending == 1 { "" } else { "s" }));
        }
        format!("Today: {}.", parts.join(" and "))
    };
    p.text(rect.left_top() + vec2(24.0, 62.0), Align2::LEFT_TOP, line, FontId::proportional(14.5), alpha(Color32::WHITE, 0.92));
    p.text(
        rect.right_bottom() + vec2(-22.0, -16.0),
        Align2::RIGHT_BOTTOM,
        chrono::Local::now().format("%A, %B %-d").to_string(),
        FontId::proportional(13.0),
        alpha(Color32::WHITE, 0.85),
    );
}

fn tiles(ui: &mut Ui, state: &mut AppState) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    let active = state.store.active().len();
    let overdue = state.store.overdue().len();
    let data = [
        ("Fact cards", state.store.cards.len(), "📇", theme::VIOLET, Section::Cards),
        ("Active applications", active, "✉", theme::BLUE, Section::Applications),
        ("Need attention", overdue + state.mail_state.pending.len(), "⏰", theme::ORANGE, Section::Applications),
        ("Unpublished changes", state.unpublished(), "🚀", theme::GREEN, Section::Publish),
    ];
    let mut go = None;
    for (i, r) in split(rect, &[1.0; 4], 10.0).into_iter().enumerate() {
        let (label, value, icon, color, target) = data[i];
        let resp = ui.interact(r, ui.id().with(("tile", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
        let r = r.translate(vec2(0.0, -3.0 * hover));
        let p = ui.painter();
        theme::glow(p, r, 18.0, color, 0.5 + 1.5 * hover);
        p.rect_filled(r, 18.0, alpha(theme::mix(Color32::from_rgb(16, 18, 42), color, 0.14 + 0.08 * hover), 0.86));
        p.rect_stroke(r, 18.0, egui::Stroke::new(1.0, alpha(color, 0.35 + 0.4 * hover)), egui::StrokeKind::Inside);
        let badge = Rect::from_min_size(r.right_top() + vec2(-52.0, 14.0), vec2(38.0, 38.0));
        theme::paint_badge(p, badge, icon, color);
        // Numbers count up when the window opens.
        let shown = ui.ctx().animate_value_with_time(resp.id.with("n"), value as f32, 0.9).round() as usize;
        p.text(r.left_top() + vec2(18.0, 12.0), Align2::LEFT_TOP, shown.to_string(), FontId::proportional(38.0), Color32::WHITE);
        p.text(r.left_bottom() + vec2(18.0, -14.0), Align2::LEFT_BOTTOM, label, FontId::proportional(13.0), theme::MUTED);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            go = Some((target, i));
        }
    }
    if let Some((target, i)) = go {
        if i == 2 {
            state.apps.filter = "attention".into();
        }
        state.go(target);
    }
}

fn pipeline(ui: &mut Ui, state: &mut AppState) {
    theme::glass().show(ui, |ui| {
        let stats = state.store.applications.stats();
        let total: usize = stats.iter().map(|s| s.1).sum();
        ui.horizontal(|ui| {
            theme::heading(ui, "Pipeline");
            ui.label(RichText::new(format!("{total} applications")).color(theme::MUTED));
        });
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        let grow = theme::ease_out((state.now - state.section_since) as f32 / 0.9);
        ui.painter().rect_filled(rect, 8.0, alpha(Color32::WHITE, 0.06));
        if total > 0 {
            let mut x = rect.left();
            for (stage, n) in &stats {
                let w = rect.width() * (*n as f32 / total as f32) * grow;
                let seg = Rect::from_min_max(pos2(x, rect.top()), pos2((x + w - 2.0).max(x), rect.bottom()));
                let c = theme::stage_color(stage);
                theme::gradient_rect(ui.painter(), seg, 7.0, c, theme::mix(c, Color32::WHITE, 0.25));
                x += w;
            }
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for stage in STAGES {
                let n = stats.iter().find(|s| s.0 == stage).map(|s| s.1).unwrap_or(0);
                if n > 0 {
                    theme::pill(ui, &format!("{} {}", stage_label(stage), n), theme::stage_color(stage));
                }
            }
        });
    });
}

fn attention(ui: &mut Ui, state: &mut AppState) {
    theme::glass().show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        ui.horizontal(|ui| {
            theme::heading(ui, "Needs attention");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if state.mail_busy {
                    theme::spinner(ui, theme::TEAL);
                } else if ui.button("✉  Check mail").clicked() {
                    state.check_mail();
                }
            });
        });
        let today = today();
        let mut open = None;
        let mut apply = None;
        let mut dismiss = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let proposals = state.mail_state.pending.clone();
            for p in &proposals {
                theme::inset().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::icon_badge(ui, "✉", theme::TEAL, 30.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&p.summary).strong());
                            ui.label(RichText::new(format!("{} · {} · “{}”", p.date, p.from, p.subject)).size(12.0).color(theme::MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Dismiss").clicked() {
                                dismiss = Some(p.uid);
                            }
                            let can_apply = p.number.is_some() || (p.kind == "applied" && !p.company.is_empty());
                            if can_apply && theme::cta(ui, "Apply", theme::TEAL, theme::BLUE).clicked() {
                                apply = Some(p.uid);
                            }
                        });
                    });
                });
            }
            let overdue: Vec<_> = state.store.overdue().into_iter().cloned().collect();
            for r in &overdue {
                let days = chrono::NaiveDate::parse_from_str(&r.due, "%Y-%m-%d")
                    .ok()
                    .zip(chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").ok())
                    .map(|(d, t)| (t - d).num_days())
                    .unwrap_or(0);
                let resp = theme::inset()
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::icon_badge(ui, "⏰", theme::ORANGE, 30.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 96.0).max(120.0));
                                ui.add(egui::Label::new(RichText::new(format!("{} · {}", r.company, r.role)).strong()).truncate());
                                let when = if days == 0 { "due today".to_string() } else { format!("{days} days overdue") };
                                ui.label(RichText::new(format!("{} · {}", if r.next_step.is_empty() { "follow-up" } else { &r.next_step }, when)).size(12.0).color(theme::MUTED));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                theme::pill(ui, &stage_label(&r.stage), theme::stage_color(&r.stage));
                            });
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    open = Some(r.number);
                }
            }
            if proposals.is_empty() && overdue.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("⭐").size(42.0));
                    ui.label(RichText::new("All clear").size(18.0).strong());
                    ui.label(RichText::new("No follow-ups are due and the mailbox has nothing new.").color(theme::MUTED));
                });
            }
        });
        if let Some(n) = open {
            state.apps.selected = Some(n);
            state.apps.filter = "all".into();
            state.go(Section::Applications);
        }
        if let Some(uid) = apply {
            state.apply_proposal(uid);
        }
        if let Some(uid) = dismiss {
            state.dismiss_proposal(uid);
        }
    });
}

fn side(ui: &mut Ui, state: &mut AppState) {
    theme::glass().show(ui, |ui| {
        ui.horizontal(|ui| {
            theme::heading(ui, "Repositories");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if state.repos_busy {
                    theme::spinner(ui, theme::GREEN);
                } else if ui.button("Open data flow").clicked() {
                    state.go(Section::Flow);
                }
            });
        });
        for kind in REPOS {
            let color = theme::repo_color(kind);
            let status = state.repos.iter().find(|r| r.kind == kind);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.5, color);
                ui.label(RichText::new(repo_label(kind)).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match status {
                    Some(s) if !s.exists => {
                        theme::pill(ui, "not found", theme::RED);
                    }
                    Some(s) => {
                        if s.changed.is_empty() && s.ahead == 0 {
                            theme::pill(ui, "clean", theme::GREEN);
                        } else {
                            if s.ahead > 0 {
                                theme::pill(ui, &format!("↑{}", s.ahead), theme::BLUE);
                            }
                            if !s.changed.is_empty() {
                                theme::pill(ui, &format!("{} changed", s.changed.len()), theme::ORANGE);
                            }
                        }
                        if s.behind > 0 {
                            theme::pill(ui, &format!("↓{}", s.behind), theme::PINK);
                        }
                    }
                    None => {
                        ui.label(RichText::new("…").color(theme::FAINT));
                    }
                });
            });
        }
    });
    ui.add_space(2.0);
    theme::glass().show(ui, |ui| {
        ui.set_min_height(ui.available_height());
        theme::heading(ui, "Activity");
        ScrollArea::vertical().id_salt("activity").auto_shrink(false).show(ui, |ui| {
            if state.mail_state.history.is_empty() {
                ui.label(RichText::new("Changes that the mailbox check makes to Applications.md show up here.").color(theme::MUTED));
            }
            for line in &state.mail_state.history {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("•").color(theme::TEAL));
                    ui.add(egui::Label::new(RichText::new(line).size(12.5).color(theme::TEXT)).wrap());
                });
            }
        });
    });
}

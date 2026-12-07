//! The Analytics section: visits, page views and clicks on vchudaev.dev.

use super::theme::{self, PX, alpha};
use super::{AppState, Msg, Section, page_header, pane, split};
use crate::analytics::{self, Day, Report, Rows};
use crate::keychain;
use bevy_egui::egui::{self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};

#[derive(Default)]
pub struct AnalyticsState {
    pub report: Report,
    pub busy: bool,
    pub error: String,
    /// Made-up numbers, shown before a token is set.
    pub sample: bool,
    loaded: bool,
    last_fetch: Option<f64>,
    has_token: Option<bool>,
}

impl AppState {
    pub fn refresh_analytics(&mut self) {
        if self.analytics.busy {
            return;
        }
        let Some(token) = keychain::get(analytics::TOKEN_ACCOUNT) else {
            self.analytics.has_token = Some(false);
            return;
        };
        self.analytics.has_token = Some(true);
        self.analytics.busy = true;
        self.analytics.last_fetch = Some(self.now);
        let a = self.store.settings.analytics.clone();
        self.spawn(move |tx| {
            let zone = if a.zone_id.trim().is_empty() { analytics::zone_id(&token, a.domain.trim()) } else { Ok(a.zone_id.trim().to_string()) };
            let r = zone.and_then(|z| {
                analytics::fetch(&token, &z, a.range_days).map(|mut r| {
                    r.zone_id = z;
                    r
                })
            });
            let _ = tx.send(Msg::Analytics(r));
        });
    }

    pub fn analytics_done(&mut self, r: Result<Report, String>) {
        self.analytics.busy = false;
        match r {
            Ok(report) => {
                if self.store.settings.analytics.zone_id.is_empty() && !report.zone_id.is_empty() {
                    self.store.settings.analytics.zone_id = report.zone_id.clone();
                    self.store.settings.save();
                    self.saved_settings = self.store.settings.clone();
                }
                self.analytics.error.clear();
                self.analytics.sample = false;
                self.analytics.report = report;
            }
            Err(e) => self.analytics.error = e,
        }
    }

    /// Forget what is known about the token, after it was changed in Settings.
    pub fn analytics_token_changed(&mut self) {
        self.analytics.has_token = None;
        self.analytics.last_fetch = None;
    }
}

fn sample() -> Report {
    let mut r = Report { fetched_at: "sample data".into(), range_days: 30, ..Default::default() };
    let today = chrono::Local::now().date_naive();
    for i in (0..30).rev() {
        let d = today - chrono::Duration::days(i);
        let wave = ((i as f32 * 0.9).sin() * 0.5 + 0.5) * 30.0 + (30 - i) as f32 * 1.4;
        let bump = if i == 6 || i == 5 { 70.0 } else { 0.0 };
        let v = (12.0 + wave + bump) as u64;
        r.days.push(Day { date: d.format("%Y-%m-%d").to_string(), requests: v * 14, visits: v, page_views: v + v / 3 });
    }
    let rows = |v: &[(&str, u64)]| -> Rows { v.iter().map(|(a, b)| (a.to_string(), *b)).collect() };
    r.pages = rows(&[("/", 1420), ("/resume.pdf", 388), ("/cases/combat-system/", 211), ("/cases/tools/", 164), ("/uses/", 73)]);
    r.countries = rows(&[("US", 812), ("CA", 240), ("DE", 133), ("GB", 121), ("PL", 64), ("NL", 41)]);
    r.referrers = rows(&[("linkedin.com", 402), ("github.com", 188), ("google.com", 96), ("t.co", 22)]);
    r.browsers = rows(&[("Chrome", 880), ("Safari", 410), ("Firefox", 96), ("Edge", 60)]);
    r.devices = rows(&[("desktop", 1010), ("mobile", 402), ("tablet", 34)]);
    r.clicks = rows(&[("resume-pdf", 312), ("contact-email", 96), ("case-combat-system", 88), ("linkedin", 71), ("github", 64), ("case-tools", 40)]);
    r
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    if !state.analytics.loaded {
        state.analytics.loaded = true;
        state.analytics.report = Report::load();
        if std::env::var("VSM_ANALYTICS_SAMPLE").is_ok() {
            state.analytics.report = sample();
            state.analytics.sample = true;
            state.analytics.has_token = Some(true);
        }
    }
    let token = *state.analytics.has_token.get_or_insert_with(|| keychain::has(analytics::TOKEN_ACCOUNT));
    let stale = state.analytics.last_fetch.is_none_or(|t| state.now - t > 600.0);
    if token && stale && !state.analytics.sample && state.store.settings.analytics.enabled {
        state.refresh_analytics();
    }

    let sub = if state.analytics.sample {
        "SAMPLE DATA. Add a Cloudflare token in Settings to see the real numbers.".to_string()
    } else if state.analytics.report.fetched_at.is_empty() {
        "Counted by Cloudflare at the edge. No tracker, no cookies.".to_string()
    } else {
        format!("Counted by Cloudflare at the edge. No tracker, no cookies. Updated {}.", state.analytics.report.fetched_at)
    };
    page_header(ui, "Analytics", &sub, |ui| {
        if state.analytics.busy {
            theme::spinner(ui, theme::TEAL);
        } else if token && ui.button("Refresh").clicked() {
            state.analytics.sample = false;
            state.analytics.last_fetch = None;
        }
    });

    let empty = state.analytics.report.days.is_empty();
    if !token && !state.analytics.sample || (empty && !state.analytics.busy) {
        setup_help(ui, state, token);
        return;
    }
    if !state.analytics.error.is_empty() {
        theme::glass_tinted(theme::RED).show(ui, |ui| {
            ui.label(RichText::new(format!("Cloudflare: {}", state.analytics.error)).color(theme::RED));
        });
    }
    let report = state.analytics.report.clone();
    let since = (state.now - state.section_since) as f32;
    let grow = theme::ease_out(since / 0.9);

    // Counters.
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
    let clicks: u64 = report.clicks.iter().map(|(_, n)| n).sum();
    let tiles = [
        ("Visits · 7 days", report.total(7, |d| d.visits), "👁", theme::TEAL),
        ("Page views · 7 days", report.total(7, |d| d.page_views), "📄", theme::VIOLET),
        ("Visits · 30 days", report.total(30, |d| d.visits), "👥", theme::PINK),
        ("Clicks · 30 days", clicks, "🖱", theme::YELLOW),
    ];
    for (i, r) in split(rect, &[1.0; 4], 10.0).into_iter().enumerate() {
        let (label, value, icon, color) = tiles[i];
        let p = ui.painter();
        p.add(egui::Shape::Vec(theme::glass_tinted(color).paint(r)));
        theme::paint_badge(p, Rect::from_min_size(pos2(r.right() - 46.0, r.top() + 14.0), vec2(32.0, 32.0)), icon, color);
        let shown = (value as f32 * grow).round() as u64;
        theme::text_shadow(p, r.left_top() + vec2(16.0, 12.0), Align2::LEFT_TOP, shown.to_string(), FontId::proportional(22.0), Color32::WHITE);
        p.text(r.left_bottom() + vec2(16.0, -14.0), Align2::LEFT_BOTTOM, label, FontId::proportional(11.0), theme::MUTED);
    }
    ui.add_space(4.0);

    // Daily chart.
    theme::glass().show(ui, |ui| {
        ui.horizontal(|ui| {
            theme::heading(ui, "Last 30 days");
            legend(ui, "page views", theme::VIOLET);
            legend(ui, "visits", theme::TEAL);
            if report.days.len() > 30 {
                ui.label(RichText::new(format!("{} days kept on this Mac", report.days.len())).size(11.0).color(theme::FAINT));
            }
        });
        chart(ui, report.last(30), grow);
    });
    ui.add_space(4.0);

    let rest = ui.available_rect_before_wrap();
    let cols = split(rest, &[1.15, 1.0, 1.0], 10.0);
    pane(ui, cols[0], |ui| {
        theme::glass().show(ui, |ui| {
            ScrollArea::vertical().id_salt("an-pages").show(ui, |ui| {
                ranked(ui, "Top pages", &report.pages, theme::VIOLET, grow, "No page views in this range yet.");
            });
        });
    });
    pane(ui, cols[1], |ui| {
        theme::glass().show(ui, |ui| {
            ScrollArea::vertical().id_salt("an-clicks").show(ui, |ui| {
                ranked(ui, "Clicks on links", &report.clicks, theme::YELLOW, grow, "No clicks yet. They appear after the click beacon is deployed with the site (see Settings, Analytics).");
            });
        });
    });
    pane(ui, cols[2], |ui| {
        theme::glass().show(ui, |ui| {
            ScrollArea::vertical().id_salt("an-who").show(ui, |ui| {
                ranked(ui, "Came from", &report.referrers, theme::PINK, grow, "No referrers: visitors typed the address or the referrer was hidden.");
                ui.add_space(6.0);
                ranked(ui, "Countries", &report.countries, theme::TEAL, grow, "");
                ui.add_space(6.0);
                ranked(ui, "Devices", &report.devices, theme::GREEN, grow, "");
                ui.add_space(6.0);
                ranked(ui, "Browsers", &report.browsers, theme::BLUE, grow, "");
                for e in &report.errors {
                    ui.label(RichText::new(e).size(11.0).color(theme::ORANGE));
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Page views are HTML answers with status 200. Bots that Cloudflare lets through are counted too.").size(11.0).color(theme::FAINT));
            });
        });
    });
}

fn legend(ui: &mut Ui, text: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, color);
    ui.label(RichText::new(text).size(11.0).color(theme::MUTED));
}

fn chart(ui: &mut Ui, days: &[Day], grow: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
    let p = ui.painter();
    let plot = Rect::from_min_max(rect.min + vec2(34.0, 6.0), rect.max - vec2(0.0, 18.0));
    let max = days.iter().map(|d| d.page_views.max(d.visits)).max().unwrap_or(1).max(4);
    for i in 0..=2 {
        let y = plot.bottom() - plot.height() * i as f32 / 2.0;
        let mut x = plot.left();
        while x < plot.right() {
            p.rect_filled(Rect::from_min_size(pos2(x, y.round()), vec2(PX, PX)), 0.0, alpha(theme::CREAM, 0.14));
            x += PX * 3.0;
        }
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, (max * i / 2).to_string(), FontId::proportional(11.0), theme::FAINT);
    }
    let n = days.len().max(1) as f32;
    let step = (plot.width() / n / PX).floor() * PX;
    let bar = (step * 0.36 / PX).floor().max(1.0) * PX;
    let hover = resp.hover_pos();
    for (i, d) in days.iter().enumerate() {
        let x = plot.left() + i as f32 * step;
        let col = Rect::from_min_max(pos2(x, plot.top()), pos2(x + step, plot.bottom()));
        let hot = hover.is_some_and(|h| col.contains(h));
        // Bars rise one after another when the section opens.
        let k = (grow * 1.6 - i as f32 / n * 0.6).clamp(0.0, 1.0);
        for (j, (v, color)) in [(d.page_views, theme::VIOLET), (d.visits, theme::TEAL)].into_iter().enumerate() {
            let h = ((v as f32 / max as f32) * plot.height() * k / PX).round() * PX;
            let b = Rect::from_min_max(pos2(x + PX + j as f32 * (bar + PX), plot.bottom() - h), pos2(x + PX + j as f32 * (bar + PX) + bar, plot.bottom()));
            p.rect_filled(b, 0.0, if hot { theme::mix(color, Color32::WHITE, 0.35) } else { color });
            if h > PX * 2.0 {
                p.rect_filled(Rect::from_min_size(b.min, vec2(bar, PX)), 0.0, theme::mix(color, Color32::WHITE, 0.6));
                p.rect_filled(Rect::from_min_max(pos2(b.right() - PX, b.top() + PX), b.max), 0.0, theme::mix(color, theme::OUTLINE, 0.35));
            }
        }
        if i % 5 == 0 || i + 1 == days.len() {
            p.text(pos2(x + step / 2.0, plot.bottom() + 4.0), Align2::CENTER_TOP, d.date.get(5..).unwrap_or(""), FontId::proportional(11.0), theme::FAINT);
        }
        if hot {
            let text = format!("{}  {} views  {} visits  {} requests", d.date, d.page_views, d.visits, d.requests);
            let galley = p.layout_no_wrap(text, FontId::proportional(11.0), theme::CREAM);
            let w = galley.size().x + 16.0;
            let at = pos2((x + step / 2.0 - w / 2.0).clamp(rect.left(), rect.right() - w), plot.top());
            let tag = Rect::from_min_size(at, vec2(w, 22.0));
            p.rect_filled(tag, 0.0, theme::OUTLINE);
            p.rect_stroke(tag, 0.0, egui::Stroke::new(PX, theme::CREAM), egui::StrokeKind::Inside);
            p.galley(tag.min + vec2(8.0, 5.0), galley, theme::CREAM);
        }
    }
    p.rect_filled(Rect::from_min_max(pos2(plot.left(), plot.bottom()), pos2(plot.right(), plot.bottom() + PX)), 0.0, alpha(theme::CREAM, 0.5));
}

fn ranked(ui: &mut Ui, title: &str, rows: &Rows, color: Color32, grow: f32, empty: &str) {
    theme::heading(ui, title);
    if rows.is_empty() {
        if !empty.is_empty() {
            ui.label(RichText::new(empty).size(11.0).color(theme::MUTED));
        }
        return;
    }
    let max = rows.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
    for (i, (name, n)) in rows.iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let p = ui.painter();
        let k = (grow * 1.5 - i as f32 * 0.05).clamp(0.0, 1.0);
        let w = ((rect.width() * (*n as f32 / max as f32) * k) / PX).round() * PX;
        let bar = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(w.max(PX), 20.0));
        p.rect_filled(bar, 0.0, alpha(color, 0.28));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(PX, bar.height())), 0.0, color);
        let name = if name.is_empty() { "(none)" } else { name.as_str() };
        p.with_clip_rect(rect.shrink2(vec2(0.0, 0.0)).with_max_x(rect.right() - 52.0)).text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(11.0), theme::TEXT);
        p.text(rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(11.0), color);
    }
}

fn setup_help(ui: &mut Ui, state: &mut AppState, token: bool) {
    ui.add_space(10.0);
    theme::glass_tinted(theme::TEAL).show(ui, |ui| {
        ui.horizontal(|ui| {
            theme::icon_badge(ui, "📈", theme::TEAL, 40.0);
            ui.vertical(|ui| {
                theme::heading(ui, if token { "No data yet" } else { "Connect Cloudflare" });
                ui.label(RichText::new("vchudaev.dev is served through Cloudflare, and Cloudflare already counts every visit. The dashboard only reads those numbers: nothing is added to the site and no cookie is set.").color(theme::MUTED));
            });
        });
        ui.add_space(6.0);
        if !state.analytics.error.is_empty() {
            ui.label(RichText::new(format!("Cloudflare: {}", state.analytics.error)).color(theme::RED));
        }
        for (n, line) in [
            "Open dash.cloudflare.com, then My Profile, API Tokens, Create Token, Create Custom Token.",
            "Give it two read permissions for the zone vchudaev.dev: Zone, Zone, Read and Zone, Analytics, Read.",
            "Paste the token in Settings, Analytics. It is stored in the macOS Keychain.",
        ]
        .iter()
        .enumerate()
        {
            ui.horizontal_wrapped(|ui| {
                theme::pill(ui, &format!("{}", n + 1), theme::YELLOW);
                ui.label(*line);
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::cta(ui, "Open settings", theme::TEAL, theme::BLUE).clicked() {
                state.settings_ui.tab = super::settings::Tab::Analytics;
                state.go(Section::Settings);
            }
            if ui.button("Show sample data").clicked() {
                state.analytics.report = sample();
                state.analytics.sample = true;
                state.analytics.has_token = Some(true);
                state.section_since = state.now;
            }
            if token && ui.button("Try again").clicked() {
                state.analytics.last_fetch = None;
                state.analytics.report.days.push(Day::default());
                state.analytics.report.days.clear();
                state.refresh_analytics();
            }
        });
    });
}

//! Colors, fonts and the small drawing helpers the whole UI is built from.

use bevy_egui::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2, epaint::Mesh, pos2, vec2,
};
use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(8, 10, 26);
pub const TEXT: Color32 = Color32::from_rgb(236, 240, 255);
pub const MUTED: Color32 = Color32::from_rgb(150, 160, 196);
pub const FAINT: Color32 = Color32::from_rgb(96, 106, 146);

pub const VIOLET: Color32 = Color32::from_rgb(150, 110, 255);
pub const PINK: Color32 = Color32::from_rgb(255, 92, 168);
pub const ORANGE: Color32 = Color32::from_rgb(255, 160, 64);
pub const YELLOW: Color32 = Color32::from_rgb(255, 214, 80);
pub const GREEN: Color32 = Color32::from_rgb(64, 224, 150);
pub const TEAL: Color32 = Color32::from_rgb(40, 210, 220);
pub const BLUE: Color32 = Color32::from_rgb(84, 150, 255);
pub const RED: Color32 = Color32::from_rgb(255, 92, 100);
pub const GRAY: Color32 = Color32::from_rgb(132, 142, 176);

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

pub fn stage_color(stage: &str) -> Color32 {
    match stage {
        "applied" => BLUE,
        "assessment" => TEAL,
        "interview" => VIOLET,
        "offer" => GREEN,
        "rejected" => RED,
        "no reply" => GRAY,
        "withdrawn" => Color32::from_rgb(190, 140, 100),
        _ => ORANGE,
    }
}

pub fn repo_color(kind: &str) -> Color32 {
    match kind {
        "journey" => VIOLET,
        "resume" => ORANGE,
        "site" => TEAL,
        _ => PINK,
    }
}

pub fn type_color(t: &str) -> Color32 {
    match t {
        "identity" => PINK,
        "story" => VIOLET,
        "experience" => BLUE,
        "project" => TEAL,
        "skill" => GREEN,
        "metric" => YELLOW,
        "uses" => ORANGE,
        "archive" => Color32::from_rgb(190, 140, 100),
        "education" => Color32::from_rgb(120, 200, 255),
        "preference" => Color32::from_rgb(255, 130, 130),
        _ => GRAY,
    }
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // System fonts are read at start; the egui defaults stay as fallbacks.
    for (name, path, family) in [
        ("sf-rounded", "/System/Library/Fonts/SFNSRounded.ttf", FontFamily::Proportional),
        ("sf-mono", "/System/Library/Fonts/SFNSMono.ttf", FontFamily::Monospace),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        for (ts, size) in [
            (egui::TextStyle::Body, 14.0),
            (egui::TextStyle::Button, 14.0),
            (egui::TextStyle::Small, 11.5),
            (egui::TextStyle::Heading, 24.0),
            (egui::TextStyle::Monospace, 12.5),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }
        let v = &mut style.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(18, 20, 44);
        v.window_stroke = Stroke::new(1.0, alpha(Color32::WHITE, 0.10));
        v.window_corner_radius = CornerRadius::same(16);
        v.window_shadow = Shadow { offset: [0, 12], blur: 40, spread: 0, color: alpha(Color32::BLACK, 0.5) };
        v.popup_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: alpha(Color32::BLACK, 0.45) };
        v.extreme_bg_color = alpha(Color32::from_rgb(6, 8, 22), 0.72);
        v.faint_bg_color = alpha(Color32::WHITE, 0.03);
        v.selection.bg_fill = alpha(VIOLET, 0.45);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = TEAL;
        let r = CornerRadius::same(9);
        v.widgets.noninteractive.corner_radius = r;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, alpha(Color32::WHITE, 0.08));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.corner_radius = r;
        v.widgets.inactive.bg_fill = alpha(Color32::WHITE, 0.07);
        v.widgets.inactive.weak_bg_fill = alpha(Color32::WHITE, 0.07);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, alpha(Color32::WHITE, 0.07));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.corner_radius = r;
        v.widgets.hovered.bg_fill = alpha(VIOLET, 0.30);
        v.widgets.hovered.weak_bg_fill = alpha(VIOLET, 0.30);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, alpha(VIOLET, 0.9));
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.active.corner_radius = r;
        v.widgets.active.bg_fill = alpha(VIOLET, 0.5);
        v.widgets.active.weak_bg_fill = alpha(VIOLET, 0.5);
        v.widgets.active.bg_stroke = Stroke::new(1.0, VIOLET);
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.open.corner_radius = r;
        v.widgets.open.bg_fill = alpha(VIOLET, 0.25);
        v.widgets.open.weak_bg_fill = alpha(VIOLET, 0.25);
    });
}

/// A translucent panel: the animated background shows through.
pub fn glass() -> Frame {
    Frame::new()
        .fill(alpha(Color32::from_rgb(16, 18, 42), 0.74))
        .stroke(Stroke::new(1.0, alpha(Color32::WHITE, 0.09)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 10], blur: 30, spread: 0, color: alpha(Color32::BLACK, 0.28) })
}

pub fn glass_tinted(tint: Color32) -> Frame {
    glass().fill(alpha(mix(Color32::from_rgb(16, 18, 42), tint, 0.16), 0.80)).stroke(Stroke::new(1.0, alpha(tint, 0.35)))
}

pub fn inset() -> Frame {
    Frame::new()
        .fill(alpha(Color32::from_rgb(6, 8, 22), 0.55))
        .stroke(Stroke::new(1.0, alpha(Color32::WHITE, 0.06)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(10))
}

fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let mut pts = Vec::with_capacity(40);
    for (c, start) in corners {
        for i in 0..=9 {
            let a = (start + i as f32 * 10.0).to_radians();
            pts.push(pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// A rounded rectangle with a diagonal gradient.
pub fn gradient_rect(painter: &Painter, rect: Rect, radius: f32, from: Color32, to: Color32) {
    let color_at = |p: Pos2| {
        let t = ((p.x - rect.left()) / rect.width().max(1.0)) * 0.7 + ((p.y - rect.top()) / rect.height().max(1.0)) * 0.3;
        mix(from, to, t)
    };
    let mut mesh = Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, color_at(center));
    let pts = rounded_outline(rect, radius);
    for p in &pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(mesh);
}

/// A soft colored glow behind a shape.
pub fn glow(painter: &Painter, rect: Rect, radius: f32, color: Color32, strength: f32) {
    for i in (1..=5).rev() {
        let grow = i as f32 * 3.0;
        painter.rect_filled(rect.expand(grow), radius + grow, alpha(color, 0.05 * strength));
    }
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(26.0).strong().color(Color32::WHITE));
}

pub fn subtitle(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.5).color(MUTED));
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(10.5).color(FAINT).strong());
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(16.0).strong().color(Color32::WHITE));
}

/// A small rounded label, for stages, tags and counters.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = galley.size() + vec2(18.0, 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, size.y / 2.0, alpha(color, 0.16));
    ui.painter().rect_stroke(rect, size.y / 2.0, Stroke::new(1.0, alpha(color, 0.45)), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(9.0, 4.0), galley, color);
    resp
}

/// A clickable filter chip with an optional count.
pub fn chip(ui: &mut Ui, text: &str, selected: bool, color: Color32) -> Response {
    let font = FontId::proportional(12.5);
    let fg = if selected { INK } else { TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = galley.size() + vec2(24.0, 12.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || selected, 0.15);
    let p = ui.painter();
    if selected {
        glow(p, rect, size.y / 2.0, color, 1.0);
        gradient_rect(p, rect, size.y / 2.0, color, mix(color, Color32::WHITE, 0.25));
    } else {
        p.rect_filled(rect, size.y / 2.0, alpha(color, 0.08 + 0.14 * hover));
        p.rect_stroke(rect, size.y / 2.0, Stroke::new(1.0, alpha(color, 0.30 + 0.4 * hover)), StrokeKind::Inside);
    }
    p.galley(rect.min + vec2(12.0, 6.0), galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The main call-to-action button, with a gradient and a glow.
pub fn cta(ui: &mut Ui, text: &str, from: Color32, to: Color32) -> Response {
    cta_enabled(ui, text, from, to, true)
}

pub fn cta_enabled(ui: &mut Ui, text: &str, from: Color32, to: Color32, enabled: bool) -> Response {
    let font = FontId::proportional(14.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let size = galley.size() + vec2(30.0, 16.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && enabled, 0.12);
    let press = if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    let rect = rect.translate(vec2(0.0, press - hover));
    let p = ui.painter();
    if enabled {
        glow(p, rect, 11.0, mix(from, to, 0.5), 0.8 + 1.4 * hover);
        gradient_rect(p, rect, 11.0, from, to);
        p.rect_filled(rect, 11.0, alpha(Color32::WHITE, 0.10 * hover));
    } else {
        p.rect_filled(rect, 11.0, alpha(Color32::WHITE, 0.06));
    }
    let fg = if enabled { Color32::WHITE } else { FAINT };
    p.galley_with_override_text_color(rect.min + vec2(15.0, 8.0), galley, fg);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// An icon in a rounded gradient square.
pub fn icon_badge(ui: &mut Ui, icon: &str, color: Color32, size: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_badge(ui.painter(), rect, icon, color);
    rect
}

pub fn paint_badge(p: &Painter, rect: Rect, icon: &str, color: Color32) {
    gradient_rect(p, rect, rect.width() * 0.3, mix(color, Color32::WHITE, 0.15), mix(color, INK, 0.35));
    p.text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(rect.width() * 0.52), Color32::WHITE);
}

/// A thin spinner made of dots.
pub fn spinner(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU + t * 5.0;
        let k = i as f32 / 8.0;
        ui.painter().circle_filled(rect.center() + vec2(a.cos(), a.sin()) * 6.5, 1.2 + 1.3 * k, alpha(color, 0.25 + 0.75 * k));
    }
    ui.ctx().request_repaint();
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// An animated switch with a label. Replaces the plain checkbox.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let font = FontId::proportional(14.0);
    let text_w = if label.is_empty() { 0.0 } else { (ui.available_width() - 48.0).max(80.0) };
    let galley = ui.painter().layout(label.to_string(), font, TEXT, text_w);
    let size = vec2(38.0 + if label.is_empty() { 0.0 } else { 10.0 + galley.size().x }, galley.size().y.max(22.0));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - 11.0), vec2(38.0, 22.0));
    let p = ui.painter();
    p.rect_filled(track, 11.0, mix(alpha(Color32::WHITE, 0.10 + 0.06 * hover), GREEN, t));
    p.rect_stroke(track, 11.0, Stroke::new(1.0, alpha(Color32::WHITE, 0.18 + 0.2 * hover)), egui::StrokeKind::Inside);
    let knob = pos2(track.left() + 11.0 + 16.0 * t, track.center().y);
    p.circle_filled(knob, 8.0, Color32::WHITE);
    p.galley(pos2(track.right() + 10.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

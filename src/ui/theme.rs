//! Colors, fonts and the small drawing helpers the whole UI is built from.

use bevy_egui::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Shadow, Shape, Stroke, Ui, Vec2, epaint::Mesh, pos2, vec2,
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

/// One "screen pixel" of the 16-bit look, in points.
pub const PX: f32 = 2.0;
pub const OUTLINE: Color32 = Color32::from_rgb(6, 5, 16);
pub const PANEL: Color32 = Color32::from_rgb(27, 24, 64);
pub const PANEL_DEEP: Color32 = Color32::from_rgb(14, 12, 36);
pub const CREAM: Color32 = Color32::from_rgb(244, 240, 224);

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, display())
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("pixelify".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/PixelifySans-Medium.ttf"))));
    fonts.font_data.insert("silkscreen".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Silkscreen-Regular.ttf"))));
    // System fonts fill the gaps (arrows, symbols); the egui defaults stay last.
    for (name, path) in [("sf", "/System/Library/Fonts/SFNSRounded.ttf"), ("sf-mono", "/System/Library/Fonts/SFNSMono.ttf")] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        }
    }
    fonts.font_data.insert("departure".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/DepartureMono-Regular.otf"))));
    let has = |fonts: &FontDefinitions, n: &str| fonts.font_data.contains_key(n);
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    // Departure Mono is the reading font; Silkscreen is for headings and Pixelify for big titles.
    let mut prop = vec!["departure".to_string()];
    let mut disp = vec!["silkscreen".to_string(), "departure".to_string()];
    let mut fancy = vec!["pixelify".to_string(), "departure".to_string()];
    let mut mono = vec!["departure".to_string()];
    if has(&fonts, "sf-mono") {
        mono.push("sf-mono".to_string());
    }
    if has(&fonts, "sf") {
        prop.push("sf".into());
        disp.push("sf".into());
        fancy.push("sf".into());
    }
    mono.extend(fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default());
    prop.extend(fallback.clone());
    disp.extend(fallback.clone());
    fancy.extend(fallback);
    fonts.families.insert(FontFamily::Name("fancy".into()), fancy);
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts.families.insert(display(), disp);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        for (ts, size) in [
            (egui::TextStyle::Body, 11.0),
            (egui::TextStyle::Button, 11.0),
            (egui::TextStyle::Small, 11.0),
            (egui::TextStyle::Heading, 22.0),
            (egui::TextStyle::Monospace, 11.0),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }
        let v = &mut style.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(PX, CREAM);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.window_shadow = Shadow { offset: [6, 6], blur: 0, spread: 0, color: alpha(Color32::BLACK, 0.55) };
        v.popup_shadow = Shadow { offset: [4, 4], blur: 0, spread: 0, color: alpha(Color32::BLACK, 0.55) };
        v.extreme_bg_color = Color32::from_rgb(9, 8, 24);
        v.faint_bg_color = alpha(Color32::WHITE, 0.03);
        v.selection.bg_fill = alpha(VIOLET, 0.55);
        v.selection.stroke = Stroke::new(PX, CREAM);
        v.hyperlink_color = TEAL;
        let r = CornerRadius::ZERO;
        v.widgets.noninteractive.corner_radius = r;
        v.widgets.noninteractive.bg_stroke = Stroke::new(PX, alpha(CREAM, 0.14));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.corner_radius = r;
        v.widgets.inactive.bg_fill = Color32::from_rgb(44, 40, 96);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 40, 96);
        v.widgets.inactive.bg_stroke = Stroke::new(PX, Color32::from_rgb(84, 78, 150));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.corner_radius = r;
        v.widgets.hovered.bg_fill = Color32::from_rgb(86, 66, 170);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(86, 66, 170);
        v.widgets.hovered.bg_stroke = Stroke::new(PX, CREAM);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.hovered.expansion = 1.0;
        v.widgets.active.corner_radius = r;
        v.widgets.active.bg_fill = VIOLET;
        v.widgets.active.weak_bg_fill = VIOLET;
        v.widgets.active.bg_stroke = Stroke::new(PX, CREAM);
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.open.corner_radius = r;
        v.widgets.open.bg_fill = Color32::from_rgb(66, 56, 140);
        v.widgets.open.weak_bg_fill = Color32::from_rgb(66, 56, 140);
    });
}

fn snap(r: Rect) -> Rect {
    Rect::from_min_max(pos2(r.min.x.round(), r.min.y.round()), pos2(r.max.x.round(), r.max.y.round()))
}

fn quad(out: &mut Vec<Shape>, r: Rect, c: Color32) {
    if r.width() > 0.0 && r.height() > 0.0 {
        out.push(Shape::rect_filled(r, 0.0, c));
    }
}

/// A rectangle whose four corner pixels are cut off.
fn notched(out: &mut Vec<Shape>, r: Rect, cut: f32, c: Color32) {
    quad(out, Rect::from_min_max(pos2(r.left() + cut, r.top()), pos2(r.right() - cut, r.top() + cut)), c);
    quad(out, Rect::from_min_max(pos2(r.left(), r.top() + cut), pos2(r.right(), r.bottom() - cut)), c);
    quad(out, Rect::from_min_max(pos2(r.left() + cut, r.bottom() - cut), pos2(r.right() - cut, r.bottom())), c);
}

/// A border of thickness `t`, optionally with cut corners.
fn ring(out: &mut Vec<Shape>, r: Rect, t: f32, cut: f32, c: Color32) {
    quad(out, Rect::from_min_max(pos2(r.left() + cut, r.top()), pos2(r.right() - cut, r.top() + t)), c);
    quad(out, Rect::from_min_max(pos2(r.left() + cut, r.bottom() - t), pos2(r.right() - cut, r.bottom())), c);
    quad(out, Rect::from_min_max(pos2(r.left(), r.top() + t.max(cut)), pos2(r.left() + t, r.bottom() - t.max(cut))), c);
    quad(out, Rect::from_min_max(pos2(r.right() - t, r.top() + t.max(cut)), pos2(r.right(), r.bottom() - t.max(cut))), c);
}

/// One row of checkerboard pixels: the 16-bit way to blend two colors.
fn dither_row(out: &mut Vec<Shape>, left: f32, right: f32, y: f32, c: Color32, phase: bool) {
    let mut mesh = Mesh::default();
    let mut x = left + if phase { PX } else { 0.0 };
    while x + PX <= right + 0.01 {
        mesh.add_colored_rect(Rect::from_min_size(pos2(x, y), vec2(PX, PX)), c);
        x += PX * 2.0;
    }
    if !mesh.is_empty() {
        out.push(Shape::mesh(mesh));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PanelKind {
    Window,
    Inset,
}

/// A 16-bit window: dark outline with cut corners, bright border, hard shadow.
#[derive(Clone, Copy)]
pub struct PixelFrame {
    fill: Color32,
    border: Color32,
    margin: Margin,
    kind: PanelKind,
}

impl PixelFrame {
    pub fn inner_margin(mut self, m: Margin) -> Self {
        self.margin = m;
        self
    }

    pub fn fill(mut self, c: Color32) -> Self {
        self.fill = c;
        self
    }

    fn edge(&self) -> f32 {
        if self.kind == PanelKind::Window { PX * 2.0 } else { PX }
    }

    pub fn paint(&self, rect: Rect) -> Vec<Shape> {
        let r = snap(rect);
        let mut out = vec![];
        match self.kind {
            PanelKind::Window => {
                notched(&mut out, r.translate(vec2(PX * 2.0, PX * 2.0)), PX, alpha(Color32::BLACK, 0.42));
                ring(&mut out, r, PX, PX, OUTLINE);
                let b = r.shrink(PX);
                ring(&mut out, b, PX, 0.0, self.border);
                let f = b.shrink(PX);
                quad(&mut out, f, self.fill);
                // A lighter band on top with a dithered edge, like a lit window title.
                let light = alpha(Color32::WHITE, 0.045);
                quad(&mut out, Rect::from_min_max(f.min, pos2(f.right(), f.top() + PX * 3.0)), light);
                dither_row(&mut out, f.left(), f.right(), f.top() + PX * 3.0, light, false);
                dither_row(&mut out, f.left(), f.right(), f.bottom() - PX * 2.0, alpha(Color32::BLACK, 0.16), true);
                quad(&mut out, Rect::from_min_max(pos2(f.left(), f.bottom() - PX), f.max), alpha(Color32::BLACK, 0.16));
                // Corner studs.
                for c in [b.left_top(), pos2(b.right() - PX, b.top()), pos2(b.left(), b.bottom() - PX), pos2(b.right() - PX, b.bottom() - PX)] {
                    quad(&mut out, Rect::from_min_size(c, vec2(PX, PX)), mix(self.border, Color32::WHITE, 0.6));
                }
            }
            PanelKind::Inset => {
                quad(&mut out, r, self.fill);
                // Sunken: dark on the top and left, light on the bottom and right.
                quad(&mut out, Rect::from_min_max(r.min, pos2(r.right(), r.top() + PX)), alpha(Color32::BLACK, 0.55));
                quad(&mut out, Rect::from_min_max(r.min, pos2(r.left() + PX, r.bottom())), alpha(Color32::BLACK, 0.55));
                quad(&mut out, Rect::from_min_max(pos2(r.left(), r.bottom() - PX), r.max), alpha(self.border, 0.35));
                quad(&mut out, Rect::from_min_max(pos2(r.right() - PX, r.top()), r.max), alpha(self.border, 0.35));
            }
        }
        out
    }

    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
        let slot = ui.painter().add(Shape::Noop);
        let e = self.edge();
        let (l, t) = (self.margin.left as f32 + e, self.margin.top as f32 + e);
        let (rt, bt) = (self.margin.right as f32 + e, self.margin.bottom as f32 + e);
        let outer = ui.available_rect_before_wrap();
        let mut inner = Rect::from_min_max(outer.min + vec2(l, t), outer.max - vec2(rt, bt));
        inner.max.x = inner.max.x.max(inner.min.x);
        inner.max.y = inner.max.y.max(inner.min.y);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let value = add(&mut child);
        let content = child.min_rect();
        let rect = Rect::from_min_max(content.min - vec2(l, t), content.max + vec2(rt, bt));
        ui.painter().set(slot, Shape::Vec(self.paint(rect)));
        let response = ui.allocate_rect(rect, Sense::hover());
        egui::InnerResponse::new(value, response)
    }
}

/// The standard window.
pub fn glass() -> PixelFrame {
    PixelFrame { fill: alpha(PANEL, 0.965), border: Color32::from_rgb(132, 124, 214), margin: Margin::same(14), kind: PanelKind::Window }
}

pub fn glass_tinted(tint: Color32) -> PixelFrame {
    PixelFrame { fill: alpha(mix(PANEL, tint, 0.18), 0.97), border: tint, margin: Margin::same(14), kind: PanelKind::Window }
}

pub fn inset() -> PixelFrame {
    PixelFrame { fill: alpha(PANEL_DEEP, 0.92), border: Color32::from_rgb(132, 124, 214), margin: Margin::same(10), kind: PanelKind::Inset }
}

/// A block filled with color bands and dithered edges between them.
pub fn gradient_rect(painter: &Painter, rect: Rect, _radius: f32, from: Color32, to: Color32) {
    let r = snap(rect);
    let mut out = vec![];
    ring(&mut out, r, PX, PX, OUTLINE);
    let f = r.shrink(PX);
    let bands = 4;
    let h = (f.height() / bands as f32 / PX).floor().max(1.0) * PX;
    for i in 0..bands {
        let top = f.top() + h * i as f32;
        let bottom = if i == bands - 1 { f.bottom() } else { top + h };
        let c = mix(from, to, i as f32 / (bands - 1) as f32);
        quad(&mut out, Rect::from_min_max(pos2(f.left(), top), pos2(f.right(), bottom)), c);
        if i > 0 {
            dither_row(&mut out, f.left(), f.right(), top, mix(from, to, (i - 1) as f32 / (bands - 1) as f32), i % 2 == 0);
        }
    }
    quad(&mut out, Rect::from_min_max(f.min, pos2(f.right(), f.top() + PX)), alpha(Color32::WHITE, 0.35));
    quad(&mut out, Rect::from_min_max(pos2(f.left(), f.bottom() - PX), f.max), alpha(Color32::BLACK, 0.25));
    painter.add(Shape::Vec(out));
}

/// A hard pixel halo around a shape. `strength` above 1 makes it brighter.
pub fn glow(painter: &Painter, rect: Rect, _radius: f32, color: Color32, strength: f32) {
    let r = snap(rect);
    let mut out = vec![];
    let a = (0.16 * strength).clamp(0.0, 0.8);
    ring(&mut out, r.expand(PX * 2.0), PX, PX, alpha(color, a * 0.5));
    ring(&mut out, r.expand(PX), PX, PX, alpha(color, a));
    painter.add(Shape::Vec(out));
}

/// Text with a hard one-pixel shadow.
pub fn text_shadow(p: &Painter, pos: Pos2, align: Align2, text: impl ToString, font: FontId, color: Color32) -> Rect {
    let text = text.to_string();
    p.text(pos + vec2(PX, PX), align, &text, font.clone(), alpha(OUTLINE, 0.9));
    p.text(pos, align, text, font, color)
}

pub fn title(ui: &mut Ui, text: &str) {
    let font = display_font(24.0);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font.clone(), Color32::WHITE);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(PX * 2.0, PX * 2.0), Sense::hover());
    let p = ui.painter();
    p.text(rect.min + vec2(PX * 2.0, PX * 2.0), Align2::LEFT_TOP, text.to_uppercase(), font.clone(), mix(VIOLET, OUTLINE, 0.55));
    p.text(rect.min + vec2(PX, PX), Align2::LEFT_TOP, text.to_uppercase(), font.clone(), OUTLINE);
    p.galley(rect.min, galley, Color32::WHITE);
}

pub fn subtitle(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(MUTED));
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).family(display()).size(8.0).color(mix(VIOLET, CREAM, 0.55)));
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).family(display()).size(12.0).color(YELLOW));
}

/// A small tag, for stages and counters.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let r = snap(rect);
    let mut out = vec![];
    quad(&mut out, r.shrink(PX), mix(PANEL_DEEP, color, 0.22));
    ring(&mut out, r, PX, PX, alpha(color, 0.85));
    ui.painter().add(Shape::Vec(out));
    ui.painter().galley(r.min + vec2(7.0, 3.0), galley, color);
    resp
}

/// A raised key: `depth` is how far it stands out, `press` pushes it in.
fn key(out: &mut Vec<Shape>, rect: Rect, depth: f32, press: f32, top: Color32, bottom: Color32, lit: f32) -> Rect {
    let r = snap(rect);
    let face = Rect::from_min_max(pos2(r.left(), r.top() + press), pos2(r.right(), r.bottom() - depth + press));
    let whole = Rect::from_min_max(face.min, pos2(r.right(), r.bottom()));
    notched(out, whole.translate(vec2(0.0, PX)), PX, alpha(Color32::BLACK, 0.35));
    ring(out, whole, PX, PX, OUTLINE);
    // The side of the key.
    quad(out, Rect::from_min_max(pos2(r.left() + PX, face.bottom() - PX), pos2(r.right() - PX, r.bottom() - PX)), mix(bottom, OUTLINE, 0.5));
    let f = Rect::from_min_max(face.min + vec2(PX, PX), face.max - vec2(PX, PX));
    let mid = f.top() + ((f.height() / 2.0) / PX).round() * PX;
    quad(out, Rect::from_min_max(f.min, pos2(f.right(), mid)), top);
    quad(out, Rect::from_min_max(pos2(f.left(), mid), f.max), bottom);
    dither_row(out, f.left(), f.right(), mid - PX, bottom, false);
    quad(out, Rect::from_min_max(f.min, pos2(f.right(), f.top() + PX)), alpha(Color32::WHITE, 0.30 + 0.3 * lit));
    quad(out, Rect::from_min_max(f.min, pos2(f.left() + PX, f.bottom())), alpha(Color32::WHITE, 0.14));
    if lit > 0.0 {
        quad(out, f, alpha(Color32::WHITE, 0.10 * lit));
    }
    face
}

/// A clickable filter chip.
pub fn chip(ui: &mut Ui, text: &str, selected: bool, color: Color32) -> Response {
    let font = FontId::proportional(11.0);
    let fg = if selected { OUTLINE } else { TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = galley.size() + vec2(20.0, 14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.10);
    let down = resp.is_pointer_button_down_on();
    let mut out = vec![];
    let (top, bottom) = if selected {
        (mix(color, Color32::WHITE, 0.25), color)
    } else {
        (mix(Color32::from_rgb(44, 40, 96), color, 0.10 + 0.25 * hover), mix(Color32::from_rgb(34, 30, 80), color, 0.10 + 0.25 * hover))
    };
    let press = if down { PX * 2.0 } else if selected { PX } else { 0.0 };
    let face = key(&mut out, rect, PX * 2.0, press, top, bottom, hover);
    ui.painter().add(Shape::Vec(out));
    ui.painter().galley(pos2(face.left() + 10.0, face.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The main action button: a chunky key that sinks when pressed.
pub fn cta(ui: &mut Ui, text: &str, from: Color32, to: Color32) -> Response {
    cta_enabled(ui, text, from, to, true)
}

pub fn cta_enabled(ui: &mut Ui, text: &str, from: Color32, to: Color32, enabled: bool) -> Response {
    let font = display_font(12.0);
    let label = text.to_uppercase();
    let galley = ui.painter().layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
    let depth = PX * 3.0;
    let size = galley.size() + vec2(28.0, 16.0 + depth);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && enabled, 0.08);
    let down = enabled && resp.is_pointer_button_down_on();
    // A short bounce after a click.
    let bounce = ui.ctx().animate_bool_with_time(resp.id.with("b"), resp.clicked(), 0.18);
    let mut out = vec![];
    let (top, bottom) = if enabled { (from, to) } else { (Color32::from_rgb(52, 48, 92), Color32::from_rgb(44, 40, 80)) };
    let press = if down { depth - PX } else { -PX * hover.round() + PX * (bounce * (1.0 - bounce) * 4.0).round() };
    let rect = rect.translate(vec2(0.0, if down { 0.0 } else { 0.0 }));
    let face = key(&mut out, rect, depth, press.max(0.0), top, bottom, if enabled { hover } else { 0.0 });
    let p = ui.painter();
    p.add(Shape::Vec(out));
    let pos = pos2(face.center().x - galley.size().x / 2.0, face.center().y - galley.size().y / 2.0 - if press < 0.0 { PX } else { 0.0 });
    if enabled {
        p.text(pos + vec2(PX, PX), Align2::LEFT_TOP, &label, font, alpha(OUTLINE, 0.75));
    }
    p.galley_with_override_text_color(pos, galley, if enabled { Color32::WHITE } else { FAINT });
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// An icon on a beveled square tile.
pub fn icon_badge(ui: &mut Ui, icon: &str, color: Color32, size: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_badge(ui.painter(), rect, icon, color);
    rect
}

pub fn paint_badge(p: &Painter, rect: Rect, icon: &str, color: Color32) {
    let r = snap(rect);
    let mut out = vec![];
    ring(&mut out, r, PX, PX, OUTLINE);
    let f = r.shrink(PX);
    quad(&mut out, f, color);
    quad(&mut out, Rect::from_min_max(f.min, pos2(f.right(), f.top() + PX)), mix(color, Color32::WHITE, 0.55));
    quad(&mut out, Rect::from_min_max(f.min, pos2(f.left() + PX, f.bottom())), mix(color, Color32::WHITE, 0.55));
    quad(&mut out, Rect::from_min_max(pos2(f.left(), f.bottom() - PX), f.max), mix(color, OUTLINE, 0.5));
    quad(&mut out, Rect::from_min_max(pos2(f.right() - PX, f.top()), f.max), mix(color, OUTLINE, 0.5));
    p.add(Shape::Vec(out));
    match super::icons::bitmap(icon) {
        Some(rows) => {
            let cell = ((r.width() - 8.0) / 10.0).floor().max(1.0);
            let origin = pos2((r.center().x - cell * 5.0).round(), (r.center().y - cell * 5.0).round());
            super::icons::paint(p, rows, origin + vec2(cell.min(PX), cell.min(PX)), cell, mix(color, OUTLINE, 0.7));
            super::icons::paint(p, rows, origin, cell, Color32::WHITE);
        }
        None => {
            p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(r.width() * 0.5), Color32::WHITE);
        }
    }
}

/// Four squares chasing each other.
pub fn spinner(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let step = (ui.input(|i| i.time) * 8.0) as usize % 4;
    let c = rect.center();
    for (i, d) in [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].into_iter().enumerate() {
        let k = (i + 4 - step) % 4;
        let a = [1.0, 0.25, 0.4, 0.65][k];
        ui.painter().rect_filled(Rect::from_center_size(c + d * 4.0, vec2(6.0, 6.0)), 0.0, alpha(color, a));
    }
    ui.ctx().request_repaint();
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Overshoots a little before it settles.
pub fn ease_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + t * t * (2.70158 * t + 1.70158)
}

/// A segmented meter, like a health bar.
pub fn meter(p: &Painter, rect: Rect, frac: f32, color: Color32) {
    let r = snap(rect);
    let mut out = vec![];
    ring(&mut out, r, PX, PX, OUTLINE);
    let f = r.shrink(PX);
    quad(&mut out, f, PANEL_DEEP);
    let seg = PX * 4.0;
    let n = (f.width() / seg).floor().max(1.0) as usize;
    let lit = (frac.clamp(0.0, 1.0) * n as f32).round() as usize;
    for i in 0..lit {
        let x = f.left() + i as f32 * seg;
        let cell = Rect::from_min_max(pos2(x, f.top()), pos2(x + seg - PX, f.bottom()));
        quad(&mut out, cell, color);
        quad(&mut out, Rect::from_min_max(cell.min, pos2(cell.right(), cell.top() + PX)), mix(color, Color32::WHITE, 0.5));
    }
    p.add(Shape::Vec(out));
}

/// A two-state switch with a square knob.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let font = FontId::proportional(11.0);
    let text_w = if label.is_empty() { 0.0 } else { (ui.available_width() - 52.0).max(80.0) };
    let galley = ui.painter().layout(label.to_string(), font, TEXT, text_w);
    let size = vec2(40.0 + if label.is_empty() { 0.0 } else { 10.0 + galley.size().x }, galley.size().y.max(22.0));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.10);
    let track = snap(Rect::from_min_size(pos2(rect.left(), rect.center().y - 10.0), vec2(40.0, 20.0)));
    let mut out = vec![];
    ring(&mut out, track, PX, PX, OUTLINE);
    quad(&mut out, track.shrink(PX), mix(PANEL_DEEP, GREEN, t * 0.85));
    let x = track.left() + PX + ((track.width() - 20.0) * t / PX).round() * PX;
    let knob = Rect::from_min_size(pos2(x, track.top() + PX), vec2(16.0, 16.0));
    quad(&mut out, knob, CREAM);
    quad(&mut out, Rect::from_min_max(pos2(knob.left(), knob.bottom() - PX * 2.0), knob.max), mix(CREAM, OUTLINE, 0.35));
    ring(&mut out, knob, PX, 0.0, OUTLINE);
    let p = ui.painter();
    p.add(Shape::Vec(out));
    p.galley(pos2(track.right() + 10.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

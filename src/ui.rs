//! The drawing kit: the theme that the Rune script picked, glass panels and bubbles, text,
//! buttons and fields. Everything here registers its glass with the shader and paints its
//! content with egui on top.

use crate::glass::{GlassLayer, Pane};
use crate::icons::icon;
use crate::script::{GlassScript, num, nums, text};
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use serde_json::Value;

pub fn rgb(c: [f32; 3]) -> Color32 {
    Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8)
}

/// The same colour at opacity `a` (whatever opacity it had before).
pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn floats(c: Color32) -> [f32; 3] {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

pub fn rect_of(v: &Value) -> Rect {
    let r = nums(v, [0.0; 4]);
    Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2].max(0.0), r[3].max(0.0)))
}

#[derive(Clone)]
pub struct Theme {
    pub accent: Color32,
    pub dark: bool,
    pub panel_radius: f32,
    pub bubble_radius: f32,
    pub bubble_tint: f32,
    pub pill_tint: f32,
    pub text: Color32,
    pub soft: Color32,
    pub faint: Color32,
    pub well: Color32,
    pub line: Color32,
}

impl Theme {
    /// Reads the script's theme for one screen and hands the optics to the shader.
    pub fn load(script: &GlassScript, section: &str, dark: bool, prefs: &Value, layer: &mut GlassLayer) -> Theme {
        let t = script.once("theme", &format!("{section}/{dark}/{prefs}"), |s| s.call("theme", (section.to_string(), dark, crate::script::to_rune(prefs.clone()))));
        let accent = nums(&t["accent"], [1.0, 0.33, 0.58]);
        // The colours glide when the screen changes.
        let ease = 0.06;
        for i in 0..3 {
            layer.accent[i] += (accent[i] - layer.accent[i]) * ease;
        }
        let defaults = [[0.22, 0.38, 1.0], [0.66, 0.26, 0.95], [0.10, 0.72, 0.86], [1.0, 0.36, 0.52]];
        for (i, d) in defaults.iter().enumerate() {
            let c = nums(&t["palette"][i], *d);
            for k in 0..3 {
                layer.palette[i][k] += (c[k] - layer.palette[i][k]) * ease;
            }
        }
        layer.optics = [num(&t["blur"], 22.0), num(&t["refraction"], 34.0), num(&t["rim"], 1.0), if dark { 1.0 } else { 0.0 }];
        layer.energy = num(&t["energy"], 1.0);
        layer.window = num(&t["window"], 1.0).clamp(0.0, 1.0);
        layer.density = num(&t["density"], if dark { 0.5 } else { 0.46 }).clamp(0.0, 0.95);
        let ink = if dark { Color32::WHITE } else { Color32::from_rgb(18, 20, 32) };
        Theme {
            accent: rgb(accent),
            dark,
            panel_radius: num(&t["panel_radius"], 30.0),
            bubble_radius: num(&t["bubble_radius"], 24.0),
            bubble_tint: num(&t["bubble_tint"], 0.2),
            pill_tint: num(&t["pill_tint"], 0.78),
            text: alpha(ink, 0.96),
            soft: alpha(ink, 0.72),
            faint: alpha(ink, 0.5),
            well: alpha(ink, if dark { 0.12 } else { 0.06 }),
            line: alpha(ink, 0.16),
        }
    }
}

/// What a screen needs while it draws one frame.
pub struct Cx<'a> {
    pub layer: &'a mut GlassLayer,
    pub script: &'a GlassScript,
    pub theme: Theme,
    /// Seconds since this screen opened.
    pub since: f32,
    pub now: f64,
    /// Counts panels, so they arrive one after another.
    index: i64,
    pub screen: Rect,
    /// 1.0 normally; falls to 0.0 while a dialog covers the screen.
    pub fade: f32,
}

pub const ROUNDED: &str = "rounded";
pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn rounded(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ROUNDED.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// The cut of the system font for a weight: 0 regular, 1 semibold, 2 bold. Rounded and
/// monospaced text keep their own family.
fn weighted(id: FontId, weight: u8) -> FontId {
    match (weight, &id.family) {
        (1, FontFamily::Proportional) => FontId::new(id.size, FontFamily::Name(SEMIBOLD.into())),
        (2.., FontFamily::Proportional) => FontId::new(id.size, FontFamily::Name(BOLD.into())),
        _ => id,
    }
}

/// The system font at a size and a weight, to measure text before it is painted.
pub fn weighted_font(size: f32, weight: u8) -> FontId {
    weighted(font(size), weight)
}

/// Paints text. `weight` 0 is regular, 1 semibold, 2 bold.
pub fn paint_text(painter: &Painter, pos: Pos2, anchor: Align2, s: &str, id: FontId, color: Color32, weight: u8) -> Rect {
    painter.text(pos, anchor, s, weighted(id, weight), color)
}

/// A line of text in the flow of a layout.
pub fn label(ui: &mut Ui, s: &str, id: FontId, color: Color32, weight: u8) -> Response {
    let id = weighted(id, weight);
    let galley = ui.painter().layout_no_wrap(s.to_string(), id.clone(), color);
    let width = galley.size().x.min(ui.available_width().max(8.0));
    let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect.expand2(vec2(1.0, 3.0)).intersect(ui.clip_rect()));
    painter.text(rect.left_top(), Align2::LEFT_TOP, s, id, color);
    response
}

/// Text that wraps inside the available width.
pub fn paragraph(ui: &mut Ui, s: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(s).font(font(size)).color(color)).wrap());
}

impl<'a> Cx<'a> {
    pub fn new(layer: &'a mut GlassLayer, script: &'a GlassScript, theme: Theme, since: f32, now: f64, screen: Rect) -> Cx<'a> {
        Cx { layer, script, theme, since, now, index: 0, screen, fade: 1.0 }
    }

    /// The next panel's arrival: (offset down, opacity, scale).
    fn arrive(&mut self) -> (f32, f32, f32) {
        self.index += 1;
        if self.since > 1.6 {
            return (0.0, self.fade, 1.0);
        }
        let v = self.script.call("enter", (self.index, self.since as f64));
        let a = nums(v.as_ref().unwrap_or(&Value::Null), [0.0, 1.0, 1.0]);
        (a[0], a[1].clamp(0.0, 1.0) * self.fade, a[2])
    }

    pub fn glass(&mut self, rect: Rect, radius: f32, tint: Option<(Color32, f32)>, opacity: f32, glow: f32, clip: Rect) {
        let (color, strength) = tint.unwrap_or((Color32::BLACK, 0.0));
        self.layer.push(Pane { rect, radius, tint: floats(color), tint_strength: strength, opacity, glow, clip, dim: false });
    }

    /// A big glass sheet with content. It slides in when the screen opens.
    pub fn panel(&mut self, root: &mut Ui, name: &str, rect: Rect, pad: f32, add: impl FnOnce(&mut Cx, &mut Ui)) {
        if !rect.is_positive() {
            return;
        }
        let (dy, opacity, scale) = self.arrive();
        let rect = Rect::from_center_size(rect.center() + vec2(0.0, dy), rect.size() * scale);
        self.glass(rect, self.theme.panel_radius, None, opacity, 0.0, self.screen);
        root.scope_builder(UiBuilder::new().id_salt(name).max_rect(rect.shrink(pad)), |ui| {
            ui.set_clip_rect(rect.shrink(2.0));
            ui.set_opacity(opacity);
            add(self, ui);
        });
    }

    /// Content on the bare background, with the same arrival as a panel.
    pub fn plain(&mut self, root: &mut Ui, name: &str, rect: Rect, add: impl FnOnce(&mut Cx, &mut Ui)) {
        let (dy, opacity, _) = self.arrive();
        root.scope_builder(UiBuilder::new().id_salt(name).max_rect(rect.translate(vec2(0.0, dy))), |ui| {
            ui.set_opacity(opacity);
            add(self, ui);
        });
    }

    /// A glass bubble that grows under the pointer and dips when pressed. Returns the click
    /// response and the rectangle to draw the content in.
    pub fn bubble(&mut self, ui: &mut Ui, id: Id, rect: Rect, radius: f32, tint: Option<(Color32, f32)>, opacity: f32) -> (Response, Rect) {
        let response = ui.interact(rect, id, Sense::click());
        let over = ui.ctx().animate_bool_with_time(id.with("over"), response.hovered(), 0.28);
        let down = ui.ctx().animate_bool_with_time(id.with("down"), response.is_pointer_button_down_on(), 0.1);
        let h = self.script.cached(&format!("hover/{:.2}", (over * 50.0).round() / 50.0), |s| s.call("hover", (((over * 50.0).round() / 50.0) as f64,)));
        let grow = nums(&h, [3.0 * over, 0.4 + 0.6 * over]);
        let dip = num(&self.script.cached(&format!("press/{:.1}", (down * 10.0).round() / 10.0), |s| s.call("press", (((down * 10.0).round() / 10.0) as f64,))), 4.0 * down);
        let drawn = rect.expand(grow[0] - dip);
        self.glass(drawn, radius, tint, opacity * ui.opacity(), grow[1], ui.clip_rect());
        (response.on_hover_cursor(egui::CursorIcon::PointingHand), drawn)
    }
}

/// Draws at a fixed place without moving the layout around it.
pub fn place<R>(ui: &mut Ui, rect: Rect, layout: egui::Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    add(&mut child)
}

/// The title row of a screen. `trailing` lays its controls out from the right edge.
pub fn header(cx: &mut Cx, root: &mut Ui, rect: Rect, title: &str, subtitle: &str, trailing: impl FnOnce(&mut Cx, &mut Ui)) {
    cx.plain(root, "header", rect, |cx, ui| {
        let painter = ui.painter().clone();
        paint_text(&painter, rect.left_top() + vec2(0.0, 2.0), Align2::LEFT_TOP, title, font(31.0), cx.theme.text, 2);
        painter.text(rect.left_top() + vec2(1.0, 43.0), Align2::LEFT_TOP, subtitle, font(13.5), cx.theme.soft);
        let controls = Rect::from_min_max(pos2(rect.left() + 300.0, rect.top() + 4.0), pos2(rect.right(), rect.top() + 44.0));
        ui.scope_builder(UiBuilder::new().max_rect(controls).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            trailing(cx, ui);
        });
    });
}

/// A glass button: a capsule with an icon and a word. `tint` makes it a prominent, coloured one.
/// Three sizes of one button: coloured (the one main action of a group), plain glass (other
/// actions) and small (a quiet action beside a value). A button that is off loses its colour.
pub fn button(cx: &mut Cx, ui: &mut Ui, id: &str, icon_name: &str, text_: &str, tint: Option<Color32>, enabled: bool, small: bool) -> bool {
    let (height, size, mark) = if small { (28.0, 12.5, 13.0) } else { (36.0, 13.5, 16.0) };
    let galley = ui.painter().layout_no_wrap(text_.to_string(), font(size), Color32::WHITE);
    let has_icon = !icon_name.is_empty();
    let pad = if small { 11.0 } else { 15.0 };
    let width = galley.size().x + if has_icon { mark + 8.0 } else { 0.0 } + if text_.is_empty() { 12.0 } else { pad * 2.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let id = ui.id().with(id);
    let tint = tint.filter(|_| enabled);
    let style = tint.map(|c| (c, cx.theme.pill_tint));
    let (response, drawn) = cx.bubble(ui, id, rect, height / 2.0, style, if enabled { 1.0 } else { 0.55 });
    let ink = if tint.is_some() { Color32::WHITE } else { cx.theme.text };
    let ink = alpha(ink, if enabled { 1.0 } else { 0.4 } * ui.opacity());
    let mut x = drawn.left() + if text_.is_empty() { 18.0 } else { pad };
    if has_icon && text_.is_empty() {
        // A button that is only an icon keeps it in the middle.
        icon(ui.painter(), icon_name, drawn.center(), mark, ink);
    } else if has_icon {
        icon(ui.painter(), icon_name, pos2(x + mark / 2.0 - 1.0, drawn.center().y), mark, ink);
        x += mark + 6.0;
    }
    paint_text(ui.painter(), pos2(x, drawn.center().y), Align2::LEFT_CENTER, text_, font(size), ink, if tint.is_some() { 1 } else { 0 });
    enabled && response.clicked()
}

/// A full-width prominent button.
pub fn wide_button(cx: &mut Cx, ui: &mut Ui, id: &str, icon_name: &str, text_: &str, tint: Color32, enabled: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let dim = if enabled { 1.0 } else { 0.4 };
    let (response, drawn) = cx.bubble(ui, ui.id().with(id), rect, 20.0, Some((tint, cx.theme.pill_tint * dim)), 1.0);
    // A button that is off shows quiet text of the theme's own colour.
    let ink = if enabled { alpha(Color32::WHITE, ui.opacity()) } else { alpha(cx.theme.text, 0.5 * ui.opacity()) };
    let galley = ui.painter().layout_no_wrap(text_.to_string(), font(14.5), ink);
    let x = drawn.center().x - (galley.size().x + 24.0) / 2.0;
    icon(ui.painter(), icon_name, pos2(x + 8.0, drawn.center().y), 17.0, ink);
    paint_text(ui.painter(), pos2(x + 24.0, drawn.center().y), Align2::LEFT_CENTER, text_, font(14.5), ink, 1);
    enabled && response.clicked()
}

/// A pill switch. The thumb is a drop of tinted glass that slides to the chosen word.
pub fn segments(cx: &mut Cx, ui: &mut Ui, id: &str, items: &[&str], selected: &mut usize, tint: Color32) {
    let widths: Vec<f32> = items.iter().map(|s| ui.painter().layout_no_wrap(s.to_string(), font(13.5), Color32::WHITE).size().x + 28.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 36.0), Sense::hover());
    let id = ui.id().with(id);
    cx.glass(rect, 18.0, None, ui.opacity(), 0.6, ui.clip_rect());
    let mut lefts = vec![rect.left() + 4.0];
    for w in &widths {
        lefts.push(lefts.last().unwrap() + w);
    }
    // The thumb glides with the script's spring.
    let target = lefts[*selected];
    let from: f32 = ui.ctx().data_mut(|d| *d.get_temp_mut_or(id.with("from"), target));
    let to: f32 = ui.ctx().data_mut(|d| *d.get_temp_mut_or(id.with("to"), target));
    let started: f64 = ui.ctx().data_mut(|d| *d.get_temp_mut_or(id.with("t"), -10.0));
    let (from, started) = if (to - target).abs() > 0.5 {
        let now_at = slide(cx, from, to, started);
        ui.ctx().data_mut(|d| {
            d.insert_temp(id.with("from"), now_at);
            d.insert_temp(id.with("to"), target);
            d.insert_temp(id.with("t"), cx.now);
        });
        (now_at, cx.now)
    } else {
        (from, started)
    };
    let x = slide(cx, from, target, started);
    let width_from = widths[*selected];
    let thumb = Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(width_from, 28.0));
    cx.glass(thumb, 14.0, Some((tint, cx.theme.pill_tint)), ui.opacity(), 1.0, ui.clip_rect());
    for (i, item) in items.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(lefts[i], rect.top() + 4.0), vec2(widths[i], 28.0));
        let r = ui.interact(cell, id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() {
            *selected = i;
        }
        let ink = if i == *selected { Color32::WHITE } else { cx.theme.text };
        paint_text(ui.painter(), cell.center(), Align2::CENTER_CENTER, item, font(13.5), alpha(ink, ui.opacity()), if i == *selected { 1 } else { 0 });
    }
}

/// Where a sliding thing is now, between `from` and `to`, `started` seconds ago.
pub fn slide(cx: &Cx, from: f32, to: f32, started: f64) -> f32 {
    let t = ((cx.now - started) / 0.5).clamp(0.0, 1.0);
    if t >= 1.0 {
        return to;
    }
    let s = num(&cx.script.call("slide", (t,)).unwrap_or(Value::Null), t as f32);
    from + (to - from) * s
}

/// A glass search capsule.
pub fn search(cx: &mut Cx, ui: &mut Ui, id: &str, value: &mut String) {
    let (rect, _) = ui.allocate_exact_size(vec2(230.0, 36.0), Sense::hover());
    cx.glass(rect, 18.0, None, ui.opacity(), 0.6, ui.clip_rect());
    icon(ui.painter(), "search", pos2(rect.left() + 18.0, rect.center().y), 15.0, cx.theme.soft);
    let inner = Rect::from_min_max(pos2(rect.left() + 32.0, rect.top() + 7.0), pos2(rect.right() - 12.0, rect.bottom() - 6.0));
    place(ui, inner, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(egui::TextEdit::singleline(value).id_salt(id).hint_text("Search").desired_width(inner.width()).font(font(13.5)).text_color(cx.theme.text));
    });
}

/// A labelled text field in a soft inset well.
pub fn field(cx: &Cx, ui: &mut Ui, id: &str, title: &str, value: &mut String, rows: usize, secret: bool, hint: &str) -> Response {
    ui.spacing_mut().item_spacing.y = 4.0;
    if !title.is_empty() {
        label(ui, title, font(11.5), cx.theme.soft, 0);
    }
    let frame = egui::Frame::new().fill(cx.theme.well).stroke(Stroke::new(1.0, cx.theme.line)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(11, 8));
    let response = frame
        .show(ui, |ui| {
            let width = ui.available_width();
            let edit = if rows > 1 { egui::TextEdit::multiline(value).desired_rows(rows) } else { egui::TextEdit::singleline(value).password(secret) };
            let edit = edit.hint_text(egui::RichText::new(hint).color(cx.theme.faint));
            ui.add(edit.id_salt(id).desired_width(width).font(font(13.5)).text_color(cx.theme.text))
        })
        .inner;
    ui.add_space(6.0);
    response
}

/// A small coloured capsule with an icon and a word.
pub fn chip(ui: &mut Ui, icon_name: &str, s: &str, color: Color32, strong: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(s.to_string(), font(11.5), color);
    let width = galley.size().x + if icon_name.is_empty() { 18.0 } else { 34.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    let o = ui.opacity();
    let ink = if ui.visuals().dark_mode { color.lerp_to_gamma(Color32::WHITE, 0.35) } else { color.lerp_to_gamma(Color32::BLACK, 0.3) };
    ui.painter().rect(rect, 12.0, alpha(color, if strong { 0.34 } else { 0.2 } * o), Stroke::new(1.0, alpha(color, if strong { 1.0 } else { 0.4 } * o)), StrokeKind::Inside);
    let mut x = rect.left() + 9.0;
    if !icon_name.is_empty() {
        icon(ui.painter(), icon_name, pos2(x + 6.0, rect.center().y), 12.0, alpha(ink, o));
        x += 16.0;
    }
    paint_text(ui.painter(), pos2(x, rect.center().y), Align2::LEFT_CENTER, s, font(11.5), alpha(ink, o), 1);
    response
}

/// The chip of an application stage; the script names its icon and colour.
pub fn stage_look(cx: &Cx, stage: &str) -> (String, Color32) {
    let v = cx.script.cached(&format!("stage/{stage}"), |s| s.call("stage", (stage.to_string(),)));
    (text(&v[0]), rgb(nums(&v[1], [0.6, 0.6, 0.7])))
}

pub fn stage_chip(cx: &Cx, ui: &mut Ui, stage: &str, strong: bool) -> Response {
    let (icon_name, color) = stage_look(cx, stage);
    let mut name = stage.to_string();
    if let Some(first) = name.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    chip(ui, &icon_name, &name, color, strong)
}

/// A round coloured badge with a white icon and a glow of its own colour.
pub fn badge(ui: &mut Ui, rect: Rect, icon_name: &str, color: Color32, radius: f32) {
    let o = ui.opacity();
    let painter = ui.painter();
    for i in 0..4 {
        let grow = 2.0 + i as f32 * 2.5;
        painter.rect_filled(rect.expand(grow).translate(vec2(0.0, 3.0)), radius + grow, alpha(color, 0.07 * o));
    }
    painter.rect_filled(rect, radius, alpha(color, o));
    // A lighter top half reads as a soft gradient.
    painter.rect_filled(Rect::from_min_max(rect.min, pos2(rect.max.x, rect.center().y)), CornerRadius { nw: radius as u8, ne: radius as u8, sw: 0, se: 0 }, alpha(Color32::WHITE, 0.14 * o));
    icon(painter, icon_name, rect.center(), rect.width() * 0.52, alpha(Color32::WHITE, o));
}

/// The small title of a panel.
pub fn section_title(cx: &Cx, ui: &mut Ui, icon_name: &str, s: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
        icon(ui.painter(), icon_name, rect.center(), 16.0, alpha(color, ui.opacity()));
        label(ui, s, font(14.5), cx.theme.text, 1);
    });
    ui.add_space(6.0);
}

/// An on/off switch.
pub fn toggle(cx: &Cx, ui: &mut Ui, id: &str, on: &mut bool, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(ui.id().with(id), *on, 0.18);
    let o = ui.opacity();
    let off = alpha(cx.theme.text, 0.18 * o);
    let fill = Color32::from_rgba_unmultiplied(
        (off.r() as f32 + (tint.r() as f32 - off.r() as f32) * t) as u8,
        (off.g() as f32 + (tint.g() as f32 - off.g() as f32) * t) as u8,
        (off.b() as f32 + (tint.b() as f32 - off.b() as f32) * t) as u8,
        ((0.18 + 0.82 * t) * 255.0 * o) as u8,
    );
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter().circle_filled(pos2(rect.left() + 12.0 + 16.0 * t, rect.center().y), 9.5, alpha(Color32::WHITE, o));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A slider from 0.0 to 1.0. With `rainbow` its track shows every hue and the thumb takes
/// the colour under it.
pub fn slider(cx: &Cx, ui: &mut Ui, id: &str, title: &str, value: &mut f64, tint: Color32, rainbow: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let o = ui.opacity();
    let painter = ui.painter().clone();
    painter.text(pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, title, font(13.5), alpha(cx.theme.text, o));
    let track = Rect::from_min_max(pos2(rect.left() + 128.0, rect.center().y - 3.0), pos2(rect.right() - 12.0, rect.center().y + 3.0));
    let response = ui.interact(track.expand2(vec2(10.0, 12.0)), ui.id().with(id), Sense::click_and_drag());
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked() || response.is_pointer_button_down_on()) {
        *value = (((at.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0) as f64 * 200.0).round() / 200.0;
    }
    let t = value.clamp(0.0, 1.0) as f32;
    let x = track.left() + track.width() * t;
    let hue = |h: f32| {
        let c = egui::ecolor::Hsva::new(h, 0.85, 1.0, 1.0);
        Color32::from(c)
    };
    let knob = if rainbow {
        let steps = 48;
        for i in 0..steps {
            let a = track.left() + track.width() * i as f32 / steps as f32;
            let b = track.left() + track.width() * (i + 1) as f32 / steps as f32 + 0.5;
            let radius = if i == 0 { CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 } } else if i == steps - 1 { CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 } } else { CornerRadius::ZERO };
            painter.rect_filled(Rect::from_min_max(pos2(a, track.top()), pos2(b, track.bottom())), radius, alpha(hue((i as f32 + 0.5) / steps as f32), o));
        }
        hue(t)
    } else {
        painter.rect_filled(track, 3.0, alpha(cx.theme.text, 0.16 * o));
        painter.rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 3.0, alpha(tint, o));
        Color32::WHITE
    };
    let grow = ui.ctx().animate_bool_with_time(ui.id().with(id).with("grab"), response.hovered() || response.dragged(), 0.12);
    painter.circle_filled(pos2(x, track.center().y + 1.0), 10.5 + grow, alpha(Color32::BLACK, 0.16 * o));
    painter.circle_filled(pos2(x, track.center().y), 9.5 + grow, alpha(Color32::WHITE, o));
    if rainbow {
        painter.circle_filled(pos2(x, track.center().y), 6.0 + grow, alpha(knob, o));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Palettes to pick from: each tile shows its colours as drops and its name. Returns the
/// tile that was clicked.
pub fn swatches(cx: &Cx, ui: &mut Ui, id: &str, options: &[(String, Vec<Color32>)], chosen: usize, tint: Color32) -> Option<usize> {
    let gap = 10.0;
    let width = ui.available_width();
    let columns = ((width + gap) / (112.0 + gap)).floor().clamp(2.0, 7.0);
    let each = (width - gap * (columns - 1.0)) / columns;
    let rows = (options.len() as f32 / columns).ceil();
    let (area, _) = ui.allocate_exact_size(vec2(width, rows * 78.0 + (rows - 1.0).max(0.0) * gap), Sense::hover());
    let o = ui.opacity();
    let painter = ui.painter().clone();
    let mut clicked = None;
    for (i, (name, colors)) in options.iter().enumerate() {
        let col = (i as f32) % columns;
        let line = (i as f32 / columns).floor();
        let rect = Rect::from_min_size(pos2(area.left() + col * (each + gap), area.top() + line * (78.0 + gap)), vec2(each, 78.0));
        let response = ui.interact(rect, ui.id().with((id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = i == chosen;
        let over = ui.ctx().animate_bool_with_time(ui.id().with((id, i, "over")), response.hovered(), 0.15);
        painter.rect(rect, 16.0, alpha(cx.theme.text, (if on { 0.10 } else { 0.05 } + 0.05 * over) * o), Stroke::new(if on { 2.0 } else { 1.0 }, if on { alpha(tint, o) } else { alpha(cx.theme.text, 0.12 * o) }), StrokeKind::Inside);
        let n = colors.len().max(1) as f32;
        let r = 12.0;
        let stride = 17.0;
        let start = rect.center().x - (n - 1.0) * stride / 2.0;
        for (k, c) in colors.iter().enumerate() {
            let at = pos2(start + k as f32 * stride, rect.top() + 28.0);
            painter.circle_filled(at, r + 1.5, alpha(Color32::WHITE, 0.9 * o));
            painter.circle_filled(at, r, alpha(*c, o));
        }
        paint_text(&painter, pos2(rect.center().x, rect.bottom() - 17.0), Align2::CENTER_CENTER, name, font(12.5), alpha(cx.theme.text, o), if on { 1 } else { 0 });
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A tick box for a list row.
pub fn tick(cx: &Cx, ui: &mut Ui, on: bool, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    if on {
        ui.painter().rect_filled(rect, 6.0, tint);
        icon(ui.painter(), "check", rect.center(), 13.0, Color32::WHITE);
    } else {
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.2, cx.theme.faint), StrokeKind::Inside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row that lights up under the pointer and can be chosen.
pub fn row(cx: &Cx, ui: &mut Ui, id: Id, height: f32, selected: Option<Color32>, add: impl FnOnce(&mut Ui, Rect)) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    let over = ui.ctx().animate_bool_with_time(id.with("over"), response.hovered(), 0.15);
    let o = ui.opacity();
    if let Some(color) = selected {
        ui.painter().rect_filled(rect, 14.0, alpha(color, color.a() as f32 / 255.0 * 0.9 * o));
    } else if over > 0.0 {
        ui.painter().rect_filled(rect, 14.0, alpha(cx.theme.text, 0.07 * over * o));
    }
    add(ui, rect);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Sets egui up for drawing on glass: clear backgrounds, soft selection, thin scroll bars.
pub fn style(ctx: &egui::Context, theme: &Theme) {
    let mut v = if theme.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(theme.text);
    // macOS thickens the stems of small text a little. This curve does the same for dark
    // text on light glass, which would otherwise come out thin and grey.
    v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::TwoCoverageMinusCoverageSq;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::TRANSPARENT;
    v.extreme_bg_color = Color32::TRANSPARENT;
    v.text_edit_bg_color = Some(Color32::TRANSPARENT);
    v.selection.bg_fill = alpha(theme.accent, 0.45);
    v.selection.stroke = Stroke::new(1.0, theme.accent);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.bg_stroke = Stroke::NONE;
        w.bg_fill = alpha(theme.text, 0.14);
        w.weak_bg_fill = Color32::TRANSPARENT;
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.inactive.bg_fill = alpha(theme.text, 0.18);
    v.widgets.hovered.bg_fill = alpha(theme.text, 0.3);
    v.widgets.active.bg_fill = alpha(theme.text, 0.4);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.interaction.selectable_labels = false;
    });
}

/// Loads the system fonts from the Mac (they are not ours to ship): SF, SF Rounded, SF Mono.
pub fn fonts(ctx: &egui::Context, face: &Value) {
    use egui::epaint::text::VariationCoords;
    // What the script's typeface() chose: the font file, the size and weight shifts, and
    // whether letters snap to pixels.
    let crisp = face["crisp"] == true;
    let scale = num(&face["scale"], 1.0).clamp(0.7, 1.5);
    let shift = num(&face["weight"], 0.0);
    let file = face["file"].as_str().unwrap_or("SFNS.ttf").to_string();
    let round_file = face["round"].as_str().unwrap_or("SFNSRounded.ttf").to_string();
    let mut defs = egui::FontDefinitions::default();
    let base = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    // A system font is one variable file. Each weight is its own cut of it, at the optical
    // size made for small text, so bold is a real bold and not a smeared regular.
    let mut cut = |name: &str, file: &str, weight: f32, optical: f32| -> bool {
        match std::fs::read(std::path::Path::new("/System/Library/Fonts").join(file)) {
            Ok(bytes) => {
                let mut data = egui::FontData::from_owned(bytes);
                data.tweak.coords = VariationCoords::new([(b"wght", (weight + shift).clamp(100.0, 900.0)), (b"opsz", optical)]);
                data.tweak.scale = scale;
                // As macOS draws text: the true outlines at their true places. "Crisp" in
                // Settings snaps the letters to whole pixels instead: sharper stems on a 1x
                // display, at the price of uneven gaps between letters.
                data.tweak.hinting = Some(crisp);
                data.tweak.subpixel_binning = Some(!crisp);
                defs.font_data.insert(name.into(), std::sync::Arc::new(data));
                true
            }
            Err(_) => false,
        }
    };
    let family = |name: &str, have: bool| {
        let mut list = base.clone();
        if have {
            list.insert(0, name.into());
        }
        list
    };
    // The weights macOS itself uses: regular 400, semibold 590, bold 700.
    let regular = family("sf", cut("sf", &file, 400.0, 17.0));
    let semibold = family("sf-semibold", cut("sf-semibold", &file, 590.0, 17.0));
    let bold = family("sf-bold", cut("sf-bold", &file, 700.0, 31.0));
    let round = family("sf-rounded", cut("sf-rounded", &round_file, 680.0, 28.0));
    let mono_ = cut("sf-mono", "SFNSMono.ttf", 450.0, 17.0);
    defs.families.insert(FontFamily::Proportional, regular);
    defs.families.insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    defs.families.insert(FontFamily::Name(BOLD.into()), bold);
    defs.families.insert(FontFamily::Name(ROUNDED.into()), round);
    if mono_ {
        defs.families.entry(FontFamily::Monospace).or_default().insert(0, "sf-mono".into());
    }
    ctx.set_fonts(defs);
}

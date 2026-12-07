//! The window: one system builds the whole interface each frame.

use crate::app::{Dash, SECTIONS, Script};
use crate::glass::{GlassLayer, GlassPlugin, Pane};
use crate::icons::icon;
use crate::{act, feed, view};
use crate::script::{GlassScript, num, nums, text};
use crate::ui::{self, Cx, Theme, alpha, font, paint_text, rect_of, rgb, rounded};
use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, Color32, Id, LayerId, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use serde_json::Value;

pub fn run() {
    let dash = Dash::new();
    let script = GlassScript::load(dash.store.settings.repo_path("manager").join("scripts/glass.rn"));
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "vchudaev Dashboard".into(),
            resolution: (1320, 860).into(),
            resize_constraints: bevy::window::WindowResizeConstraints { min_width: 1080.0, min_height: 700.0, ..default() },
            // The colour field runs under the title bar, as in Apple's own apps.
            titlebar_transparent: true,
            titlebar_show_title: false,
            fullsize_content_view: true,
            // The window can be see-through (Settings, "Window opacity"). macOS blurs what is
            // behind it, see glass.rs.
            transparent: true,
            composite_alpha_mode: bevy::window::CompositeAlphaMode::PostMultiplied,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .add_plugins(GlassPlugin)
    .insert_resource(ClearColor(Color::NONE))
    .insert_resource(dash)
    .insert_resource(Script(script))
    .insert_resource(bevy::winit::WinitSettings {
        focused_mode: bevy::winit::UpdateMode::Continuous,
        unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(std::time::Duration::from_millis(250)),
    })
    .add_systems(Startup, |mut dash: ResMut<Dash>| {
        dash.refresh_repos();
        if std::env::var("GLASS_SNAPSHOT").is_err() {
            dash.refresh_analytics();
            if dash.store.settings.mail.enabled && dash.store.settings.mail.check_on_start {
                dash.check_mail();
            }
            if dash.store.settings.update.check_on_start {
                dash.check_update();
            }
        }
    })
    .add_systems(EguiPrimaryContextPass, frame);
    if let Ok(dir) = std::env::var("GLASS_SNAPSHOT") {
        let _ = std::fs::create_dir_all(&dir);
        app.insert_resource(bevy::winit::WinitSettings { focused_mode: bevy::winit::UpdateMode::Continuous, unfocused_mode: bevy::winit::UpdateMode::Continuous });
        app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default());
        app.insert_resource(Snapshot { dir, step: 0, since: 0.0 }).add_systems(Update, snapshot);
    }
    app.run();
}

#[derive(Resource)]
struct Snapshot {
    dir: String,
    step: usize,
    since: f32,
}

/// GLASS_SNAPSHOT=<dir> saves a picture of every screen, then quits.
fn snapshot(mut commands: Commands, mut snap: ResMut<Snapshot>, mut dash: ResMut<Dash>, time: Res<Time>, diagnostics: Res<bevy::diagnostic::DiagnosticsStore>) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let t = time.elapsed_secs();
    if t < 2.0 {
        return;
    }
    let only = std::env::var("GLASS_SECTION").ok();
    let list: Vec<&str> = SECTIONS.iter().copied().filter(|s| only.as_deref().is_none_or(|o| o == *s)).collect();
    let index = snap.step / 2;
    if index >= list.len() {
        if t - snap.since > 1.0 {
            std::process::exit(0);
        }
        return;
    }
    if snap.step % 2 == 0 {
        dash.go(list[index]);
        if std::env::var("GLASS_SNAPSHOT_OPEN").is_ok() {
            match list[index] {
                "applications" => {
                    if let Some(row) = dash.store.applications.rows.last().cloned() {
                        act::open_application(&mut dash, row);
                    }
                }
                "cards" => act::open_card(&mut dash, None),
                _ => {}
            }
        }
        // GLASS_DO='[["set","apps.filter",1],["apps.open",57]]' runs actions before the picture.
        if let Some(list) = std::env::var("GLASS_DO").ok().and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok()) {
            for action in &list {
                act::run(&mut dash, action);
            }
        }
        snap.step += 1;
        snap.since = t;
    } else if t - snap.since > 2.4 {
        if let Some(ms) = diagnostics.get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.average()) {
            eprintln!("{}: mean frame time {ms:.1} ms", list[index]);
        }
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("{}/{}-{}.png", snap.dir, index + 1, list[index])));
        snap.step += 1;
        snap.since = t;
    }
}

fn frame(mut contexts: EguiContexts, mut dash: ResMut<Dash>, mut script: ResMut<Script>, mut layer: ResMut<GlassLayer>, time: Res<Time>) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let dash = &mut *dash;
    // The typeface from Settings. Fonts load again when it changes, but not in the middle
    // of a drag on a slider.
    let face = {
        let prefs = dash.prefs();
        script.0.once("typeface", &prefs.to_string(), |s| s.call("typeface", (crate::script::to_rune(prefs.clone()),)))
    };
    let face_key = face.to_string();
    if !dash.fonts_ready || (dash.fonts_for != face_key && !ctx.input(|i| i.pointer.primary_down())) {
        // New fonts take effect on the next pass, so nothing is drawn in this one.
        ui::fonts(&ctx, &face);
        dash.fonts_ready = true;
        dash.fonts_for = face_key;
        ctx.request_repaint();
        return Ok(());
    }
    dash.now = time.elapsed_secs_f64();
    dash.poll();
    if let Some((line, error)) = script.0.watch(dash.now) {
        dash.toast(line, error);
        dash.section_since = dash.now;
    }
    let script = &script.0;

    // Command+1…8 picks a screen, Command+R reads everything again.
    let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8];
    for (i, key) in keys.iter().enumerate() {
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, *key)) {
            dash.go(SECTIONS[i]);
        }
    }
    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
        dash.go("settings");
    }
    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::R)) {
        dash.reload();
        dash.toast("Everything is read again.", false);
    }

    layer.begin();
    // The look preferences from Settings. The script turns them into the theme and the scene.
    let prefs = dash.prefs();
    dash.dark = match prefs["appearance"].as_u64() {
        Some(1) => false,
        Some(2) => true,
        _ => dash.system_dark,
    };
    let theme = Theme::load(script, &dash.section, dash.dark, &prefs, &mut layer);
    // The script's scene: the colour of the clouds, their life, and the soap bubbles.
    let scene = script.call("scene", (dash.section.clone(), dash.now, ctx.content_rect().width() as f64, ctx.content_rect().height() as f64, crate::script::to_rune(prefs.clone()))).unwrap_or(Value::Null);
    if let Some(palette) = scene["palette"].as_array().filter(|p| p.len() == 4) {
        for (i, c) in palette.iter().enumerate() {
            // Glide, so a new palette pours in instead of snapping.
            let to = nums(c, layer.palette[i]);
            for k in 0..3 {
                layer.palette[i][k] += (to[k] - layer.palette[i][k]) * 0.08;
            }
        }
    }
    if scene["energy"].is_number() {
        layer.energy = num(&scene["energy"], layer.energy);
    }
    ui::style(&ctx, &theme);
    let screen = ctx.content_rect();
    layer.pointer = ctx.pointer_latest_pos().unwrap_or(pos2(-1000.0, -1000.0));
    layer.pressed = ctx.input(|i| i.pointer.primary_down());

    let side_open = match dash.section.as_str() {
        "applications" => dash.apps.draft.is_some(),
        _ => false,
    };
    let detail = ctx.animate_bool_with_time(Id::new("detail"), side_open, 0.5);
    let detail = if detail > 0.0 && detail < 1.0 { num(&script.call("spring", (detail as f64,)).unwrap_or(Value::Null), detail) } else { detail };
    let section = dash.section.clone();
    let layout = script.call("layout", (section.clone(), screen.width() as f64, screen.height() as f64, detail as f64)).unwrap_or(Value::Null);

    let since = (dash.now - dash.section_since) as f32;
    // The card editor belongs to the cards screen.
    if section != "cards" {
        dash.cards.draft = None;
    }
    // The script builds the screen from the app's data.
    let function = if section == "overview" { "overview".to_string() } else { format!("screen_{section}") };
    let tree = script.view(&function, feed::build(&section, dash, since, detail), screen.width() as f64, screen.height() as f64);

    let mut cx = Cx::new(&mut layer, script, theme, since, dash.now, screen);
    let mut root = Ui::new(ctx.clone(), "root".into(), UiBuilder::new().layer_id(LayerId::background()).max_rect(screen));
    sidebar(&mut cx, dash, &mut root, rect_of(&layout["sidebar"]));
    // A dialog takes the stage: the screen under it fades away and stops reacting.
    cx.fade = 1.0 - ctx.animate_bool_with_time(Id::new("dialog-open"), tree["dialog"].is_object(), 0.25);
    let mut draw = view::Draw { st: &mut dash.ui, out: vec![] };
    let header = rect_of(&layout["header"]);
    if tree.is_null() {
        // The script could not build the screen; say why, in place of the screen.
        let why = script.problem(&function).unwrap_or_else(|| format!("{function}() gave no answer"));
        ui::header(&mut cx, &mut root, header, "glass.rn", "The script could not build this screen.", |_, _| {});
        let rect = Rect::from_min_max(pos2(header.left() - 6.0, header.bottom() + 14.0), screen.max - egui::vec2(18.0, 18.0));
        cx.panel(&mut root, "problem", rect, 24.0, |cx, ui| {
            ui::section_title(cx, ui, "wand", &format!("{function}() failed"), ui::rgb([1.0, 0.36, 0.34]));
            ui::paragraph(ui, &why, 13.5, cx.theme.soft);
        });
    } else if cx.fade >= 0.02 {
        ui::header(&mut cx, &mut root, header, &text(&tree["title"]), &text(&tree["subtitle"]), |cx, ui| view::tools(cx, ui, &mut draw, &tree["tools"]));
        view::nodes(&mut cx, &mut root, &mut draw, &tree["nodes"]);
    }
    if tree["dialog"].is_object() {
        view::dialog(&mut cx, &ctx, &mut draw, &tree["dialog"]);
    }
    // Clicks become actions; the app carries them out.
    let asked = std::mem::take(&mut draw.out);
    for action in &asked {
        act::run(dash, action);
    }
    if !ctx.input(|i| i.pointer.primary_down()) {
        dash.save_prefs();
    }
    toasts(&mut cx, dash, &ctx);
    // Soap bubbles drift in front of everything; text stays on top of them.
    for b in scene["bubbles"].as_array().map(|b| b.as_slice()).unwrap_or(&[]).iter().take(12) {
        let [x, y, r] = nums(b, [0.0, 0.0, 0.0]);
        let opacity = num(&b[5], 0.3).clamp(0.0, 1.0) * cx.fade.max(0.25);
        if r > 1.0 && opacity > 0.01 {
            cx.glass(Rect::from_center_size(pos2(x, y), egui::Vec2::splat(r * 2.0)), r, Some((ui::rgb(nums(&b[3], [1.0, 1.0, 1.0])), num(&b[4], 0.1))), opacity, 0.0, screen);
        }
    }
    Ok(())
}

fn sidebar(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, rect: Rect) {
    cx.glass(rect, cx.theme.panel_radius, None, 1.0, 0.0, cx.screen);
    let painter = root.painter().clone();
    let nav = cx.script.cached("nav", |s| s.call("nav", ()));
    let items: Vec<Value> = nav.as_array().cloned().unwrap_or_default();

    // The mark and the name. The window buttons sit above the panel, on the background.
    let top = rect.top() + 24.0;
    icon(&painter, "sparkles", pos2(rect.left() + 30.0, top + 16.0), 26.0, cx.theme.accent);
    paint_text(&painter, pos2(rect.left() + 50.0, top + 2.0), Align2::LEFT_TOP, "vchudaev", rounded(16.0), cx.theme.text, 1);
    painter.text(pos2(rect.left() + 50.0, top + 21.0), Align2::LEFT_TOP, "Dashboard", font(11.5), cx.theme.soft);

    let first = top + 56.0;
    let step = 42.0;
    let chosen = items.iter().position(|i| text(&i[0]) == dash.section).unwrap_or(0);
    // An item marked "foot" sits at the bottom, above the script line.
    let place_of = |i: usize| -> f32 {
        if text(&items[i][4]) == "foot" {
            let after = items[i + 1..].iter().filter(|x| text(&x[4]) == "foot").count();
            rect.bottom() - 62.0 - 36.0 - after as f32 * step
        } else {
            first + items[..i].iter().filter(|x| text(&x[4]) != "foot").count() as f32 * step
        }
    };
    let target = if items.is_empty() { first } else { place_of(chosen) };
    if dash.pill_at < 0.0 {
        dash.pill_from = target;
        dash.pill_at = target;
    }
    if (dash.pill_at - target).abs() > 0.5 {
        dash.pill_from = ui::slide(cx, dash.pill_from, dash.pill_at, dash.pill_since);
        dash.pill_at = target;
        dash.pill_since = dash.now;
    }
    let y = ui::slide(cx, dash.pill_from, dash.pill_at, dash.pill_since);
    let color = rgb(nums(&items.get(chosen).map(|i| i[3].clone()).unwrap_or(Value::Null), [1.0, 0.33, 0.58]));
    // The pill stretches a little while it travels, like a drop.
    let travel = ((y - target).abs() / step).min(1.0);
    let pill = Rect::from_min_size(pos2(rect.left() + 10.0, y - travel * 3.0), vec2(rect.width() - 20.0, 36.0 + travel * 6.0));
    cx.glass(pill, 18.0, Some((color, cx.theme.pill_tint)), 1.0, 1.0, cx.screen);

    for (i, item) in items.iter().enumerate() {
        let id = text(&item[0]);
        let cell = Rect::from_min_size(pos2(rect.left() + 10.0, place_of(i)), vec2(rect.width() - 20.0, 36.0));
        let response = root.interact(cell, Id::new(("nav", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = i == chosen;
        let over = root.ctx().animate_bool_with_time(Id::new(("nav-over", i)), response.hovered() && !on, 0.15);
        if over > 0.0 {
            painter.rect_filled(cell, 18.0, alpha(cx.theme.text, 0.07 * over));
        }
        let tone = rgb(nums(&item[3], [1.0, 1.0, 1.0]));
        icon(&painter, &text(&item[2]), pos2(cell.left() + 22.0, cell.center().y), 17.0, if on { Color32::WHITE } else { tone });
        paint_text(&painter, pos2(cell.left() + 42.0, cell.center().y), Align2::LEFT_CENTER, &text(&item[1]), font(14.0), if on { Color32::WHITE } else { cx.theme.text }, if on { 1 } else { 0 });
        let count = match id.as_str() {
            "applications" => dash.store.active().len(),
            "cards" => dash.store.cards.len(),
            "publish" => dash.changed_files(),
            "mail" => dash.mail_state.pending.len(),
            _ => 0,
        };
        if count > 0 {
            let s = count.to_string();
            let w = 14.0 + 6.5 * s.len() as f32;
            let b = Rect::from_center_size(pos2(cell.right() - 12.0 - w / 2.0, cell.center().y), vec2(w, 18.0));
            painter.rect_filled(b, 9.0, alpha(if on { Color32::WHITE } else { cx.theme.text }, if on { 0.24 } else { 0.09 }));
            painter.text(b.center(), Align2::CENTER_CENTER, s, font(10.5), if on { Color32::WHITE } else { cx.theme.soft });
        }
        if response.clicked() {
            dash.go(&id);
        }
    }

    // The foot: which script draws this look. A click opens it in your editor.
    let foot = Rect::from_min_max(pos2(rect.left() + 12.0, rect.bottom() - 54.0), pos2(rect.right() - 12.0, rect.bottom() - 12.0));
    let response = root.interact(foot, Id::new("script-foot"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        painter.rect_filled(foot, 14.0, alpha(cx.theme.text, 0.07));
    }
    let ok = cx.script.warning.is_none();
    let dot = if ok { Color32::from_rgb(70, 220, 120) } else { Color32::from_rgb(255, 90, 80) };
    painter.circle_filled(pos2(foot.left() + 12.0, foot.top() + 14.0), 7.0, alpha(dot, 0.25));
    painter.circle_filled(pos2(foot.left() + 12.0, foot.top() + 14.0), 3.5, dot);
    painter.text(pos2(foot.left() + 24.0, foot.top() + 6.0), Align2::LEFT_TOP, "Look: glass.rn (Rune)", font(11.5), cx.theme.text);
    let state = if !ok { "error, built-in look is on" } else if cx.script.origin == "built-in" { "built-in copy" } else { "live, edit and save" };
    painter.text(pos2(foot.left() + 24.0, foot.top() + 22.0), Align2::LEFT_TOP, state, font(10.5), cx.theme.soft);
    if response.clicked() {
        let path = cx.script.path.to_string_lossy().to_string();
        std::thread::spawn(move || {
            crate::shell::run("open", &["-t", &path], None, None);
        });
    }
}

fn toasts(cx: &mut Cx, dash: &mut Dash, ctx: &egui::Context) {
    let painter = ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toasts")));
    let mut y = cx.screen.bottom() - 30.0;
    for toast in dash.toasts.iter().rev() {
        let life = if toast.error { 7.0 } else { 3.5 };
        let motion = nums(&cx.script.call("toast", (cx.now - toast.born, life)).unwrap_or(Value::Null), [0.0, 1.0]);
        let galley = painter.layout_no_wrap(toast.text.clone(), font(13.5), cx.theme.text);
        let width = (galley.size().x + 58.0).min(cx.screen.width() - 80.0);
        let rect = Rect::from_center_size(pos2(cx.screen.center().x + 116.0, y - 21.0 + motion[0]), vec2(width, 42.0));
        let tone = if toast.error { Color32::from_rgb(255, 80, 70) } else { Color32::from_rgb(60, 210, 110) };
        cx.layer.push(Pane { rect, radius: 21.0, tint: [tone.r() as f32 / 255.0, tone.g() as f32 / 255.0, tone.b() as f32 / 255.0], tint_strength: 0.32, opacity: motion[1], glow: 0.0, clip: cx.screen, dim: false });
        let clipped = painter.with_clip_rect(rect.shrink2(vec2(14.0, 0.0)));
        icon(&clipped, if toast.error { "cross" } else { "check" }, pos2(rect.left() + 24.0, rect.center().y), 15.0, alpha(Color32::WHITE, motion[1]));
        clipped.text(pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, &toast.text, font(13.5), alpha(cx.theme.text, motion[1]));
        y -= 50.0;
    }
}

//! The data flow diagram: where facts come from, what the app writes and
//! what happens after a push. Arrows are animated; nodes show live numbers.

use super::theme::{self, alpha};
use super::{AppState, Section, page_header};
use bevy_egui::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, epaint::CubicBezierShape, pos2, vec2,
};

struct Node {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    color: Color32,
    pos: (f32, f32),
    about: &'static str,
    go: Option<Section>,
}

struct Edge {
    from: &'static str,
    to: &'static str,
    label: &'static str,
    /// Draw a second stream of dots going back.
    both: bool,
}

const NODES: &[Node] = &[
    Node { id: "you", title: "You", icon: "👤", color: theme::PINK, pos: (0.0, 0.5), about: "Facts and notes you type, vacancies you paste.", go: Some(Section::Cards) },
    Node { id: "mail", title: "contact@ mailbox", icon: "✉", color: theme::TEAL, pos: (0.0, 0.06), about: "Google Workspace mailbox. Read over IMAP when the app starts. Nothing is changed in the mailbox.", go: Some(Section::Settings) },
    Node { id: "claude", title: "Claude (MCP)", icon: "💬", color: theme::ORANGE, pos: (0.0, 0.94), about: "Claude Code or Claude Desktop drive the same data through the built-in MCP server (12 tools).", go: Some(Section::Settings) },
    Node { id: "app", title: "Dashboard", icon: "✨", color: theme::VIOLET, pos: (0.345, 0.5), about: "This app: Rust, Bevy and Rune scripts.", go: Some(Section::Overview) },
    Node { id: "journey", title: "vchudaev_journey", icon: "📇", color: theme::VIOLET, pos: (0.69, 0.06), about: "Private repo: fact cards, Applications.md, cover letters.", go: Some(Section::Cards) },
    Node { id: "ai", title: "AI engine", icon: "💡", color: theme::YELLOW, pos: (0.345, 0.06), about: "Claude API, ChatGPT API or claude -p. Gets the cards and the need, returns a draft.", go: Some(Section::Compose) },
    Node { id: "busybar", title: "Busy Bar", icon: "📟", color: theme::GREEN, pos: (0.345, 0.94), about: "Desk display. Shows follow-ups that are due and blinks on new mail.", go: Some(Section::Settings) },
    Node { id: "resume", title: "vchudaev_resume", icon: "📄", color: theme::ORANGE, pos: (0.69, 0.36), about: "Public repo: resume variants (Markdown, PDF, DOCX) and Showcase.", go: Some(Section::Publish) },
    Node { id: "site", title: "vchudaev_site", icon: "🌐", color: theme::TEAL, pos: (0.69, 0.65), about: "Public repo: the Astro site. A push starts GitHub Actions.", go: Some(Section::Publish) },
    Node { id: "actions", title: "GitHub Actions", icon: "⚙", color: theme::BLUE, pos: (1.0, 0.65), about: "Builds the site and deploys it.", go: None },
    Node { id: "pi", title: "Raspberry Pi", icon: "🍓", color: theme::PINK, pos: (1.0, 0.36), about: "Serves vchudaev.dev.", go: None },
    Node { id: "repo", title: "App repo", icon: "📦", color: theme::PINK, pos: (0.69, 0.94), about: "New commits here become an in-app update.", go: Some(Section::Settings) },
];

const EDGES: &[Edge] = &[
    Edge { from: "you", to: "app", label: "facts", both: false },
    Edge { from: "mail", to: "app", label: "replies (IMAP)", both: false },
    Edge { from: "claude", to: "app", label: "MCP tools", both: true },
    Edge { from: "app", to: "ai", label: "cards + need → draft", both: true },
    Edge { from: "app", to: "journey", label: "cards, applications", both: false },
    Edge { from: "app", to: "resume", label: "resumes", both: false },
    Edge { from: "app", to: "site", label: "content, pages", both: false },
    Edge { from: "resume", to: "site", label: "resume files", both: false },
    Edge { from: "site", to: "actions", label: "push", both: false },
    Edge { from: "actions", to: "pi", label: "deploy", both: false },
    Edge { from: "app", to: "busybar", label: "follow-ups", both: false },
    Edge { from: "repo", to: "app", label: "self-update", both: false },
];

const NODE: (f32, f32) = (176.0, 62.0);

fn bezier(p: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    pos2(
        w[0] * p[0].x + w[1] * p[1].x + w[2] * p[2].x + w[3] * p[3].x,
        w[0] * p[0].y + w[1] * p[1].y + w[2] * p[2].y + w[3] * p[3].y,
    )
}

/// Connects the sides of two boxes that face each other.
fn route(a: Rect, b: Rect) -> [Pos2; 4] {
    let d = b.center() - a.center();
    if d.x.abs() > d.y.abs() * 1.2 {
        let (s, e) = if d.x > 0.0 { (a.right_center(), b.left_center()) } else { (a.left_center(), b.right_center()) };
        let k = (e.x - s.x) * 0.5;
        [s, s + vec2(k, 0.0), e - vec2(k, 0.0), e]
    } else {
        let (s, e) = if d.y > 0.0 { (a.center_bottom(), b.center_top()) } else { (a.center_top(), b.center_bottom()) };
        let k = (e.y - s.y) * 0.5;
        [s, s + vec2(0.0, k), e - vec2(0.0, k), e]
    }
}

fn live_line(state: &AppState, id: &str) -> String {
    let repo = |kind: &str| match state.repos.iter().find(|r| r.kind == kind) {
        Some(r) if !r.exists => "not found".to_string(),
        Some(r) if r.changed.is_empty() && r.ahead == 0 => format!("{} · clean", r.branch),
        Some(r) => format!("{} · {} changed", r.branch, r.changed.len() + r.ahead as usize),
        None => "…".to_string(),
    };
    match id {
        "you" => "the source of truth".into(),
        "mail" => {
            if !state.store.settings.mail.enabled {
                "check is off".into()
            } else if state.mail_state.last_scan.is_empty() {
                "not checked yet".into()
            } else {
                format!("checked {}", state.mail_state.last_scan)
            }
        }
        "claude" => "12 tools over stdio".into(),
        "app" => "Rust + Bevy + Rune".to_string(),
        "journey" => format!("{} cards · {} apps", state.store.cards.len(), state.store.applications.rows.len()),
        "ai" => crate::ai::PROVIDERS.iter().find(|p| p.0 == state.store.settings.provider).map(|p| p.1).unwrap_or("Claude API").to_string(),
        "busybar" => if state.store.settings.busy_bar.enabled { format!("{} follow-ups due", state.store.overdue().len()) } else { "sync is off".into() },
        "resume" => repo("resume"),
        "site" => repo("site"),
        "actions" => "build + deploy".into(),
        "pi" => "serves vchudaev.dev".into(),
        "repo" => match &state.update {
            Some(u) if u.behind > 0 => format!("{} new commits", u.behind),
            Some(u) if !u.has_remote => "no remote yet".into(),
            _ => repo("manager"),
        },
        _ => String::new(),
    }
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    page_header(ui, "Data flow", "How facts travel from you to vchudaev.dev. Click a box to open its section.", |ui| {
        if state.repos_busy {
            theme::spinner(ui, theme::TEAL);
        } else if ui.button("Refresh").clicked() {
            state.refresh_repos();
        }
    });
    let mut go = None;
    theme::glass().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        let (canvas, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let p = ui.painter_at(canvas);
        let t = if state.store.settings.animations { state.now as f32 } else { 0.0 };
        let area = canvas.shrink2(vec2(NODE.0 * 0.5 + 6.0, NODE.1 * 0.5 + 8.0));
        let rect_of = |n: &Node| {
            Rect::from_center_size(
                pos2(area.left() + n.pos.0 * area.width(), area.top() + n.pos.1 * area.height()),
                vec2(NODE.0, NODE.1),
            )
        };
        let find = |id: &str| NODES.iter().find(|n| n.id == id).unwrap();
        let hovered: Option<&'static str> = ui.input(|i| i.pointer.hover_pos()).and_then(|pos| NODES.iter().find(|n| rect_of(n).contains(pos)).map(|n| n.id));

        let mut labels: Vec<(Pos2, &str, Color32, f32)> = vec![];
        for (i, e) in EDGES.iter().enumerate() {
            let (a, b) = (find(e.from), find(e.to));
            let pts = route(rect_of(a), rect_of(b));
            let lit = hovered.is_none_or(|h| h == e.from || h == e.to);
            let strength = if lit { 1.0 } else { 0.25 };
            let color = theme::mix(a.color, b.color, 0.5);
            p.add(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(5.0, alpha(color, 0.10 * strength))));
            p.add(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(1.6, alpha(color, 0.55 * strength))));
            // Arrow head.
            let tip = pts[3];
            let dir = (tip - bezier(pts, 0.93)).normalized();
            let n = vec2(-dir.y, dir.x);
            p.add(egui::Shape::convex_polygon(
                vec![tip, tip - dir * 10.0 + n * 5.0, tip - dir * 10.0 - n * 5.0],
                alpha(color, strength),
                Stroke::NONE,
            ));
            // Packets that run along the arrow.
            for k in 0..3 {
                let phase = (t * 0.28 + k as f32 / 3.0 + i as f32 * 0.137).fract();
                let fade = (phase * (1.0 - phase) * 4.0).min(1.0) * strength;
                let at = bezier(pts, phase);
                p.rect_filled(egui::Rect::from_center_size(at, egui::Vec2::splat(12.0)), 0.0, alpha(color, 0.18 * fade));
                p.rect_filled(egui::Rect::from_center_size(at, egui::Vec2::splat(6.0)), 0.0, alpha(Color32::WHITE, 0.95 * fade));
                if e.both {
                    let back = bezier(pts, 1.0 - (phase + 0.5).fract());
                    p.rect_filled(egui::Rect::from_center_size(back, egui::Vec2::splat(4.0)), 0.0, alpha(b.color, 0.9 * fade));
                }
            }
            labels.push((bezier(pts, if e.from == "app" { 0.64 } else if e.to == "app" { 0.36 } else { 0.5 }), e.label, color, strength));
        }

        for n in NODES {
            let rect = rect_of(n);
            let resp = ui.interact(rect, ui.id().with(n.id), if n.go.is_some() { Sense::click() } else { Sense::hover() });
            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
            let lit = hovered.is_none_or(|h| h == n.id || EDGES.iter().any(|e| (e.from == h && e.to == n.id) || (e.to == h && e.from == n.id)));
            let dim = if lit { 1.0 } else { 0.45 };
            let hub = n.id == "app";
            let breathe = if hub { 0.5 + 0.5 * (t * 1.6).sin() } else { 0.0 };
            let rect = rect.expand(2.0 * hover + if hub { 4.0 } else { 0.0 });
            theme::glow(&p, rect, 16.0, n.color, (0.6 + 1.6 * hover + 1.2 * breathe) * dim);
            if hub {
                theme::gradient_rect(&p, rect, 16.0, theme::VIOLET, theme::PINK);
            } else {
                p.rect_filled(rect, 0.0, alpha(theme::mix(Color32::from_rgb(16, 18, 42), n.color, 0.16), 0.95 * dim));
                p.rect_stroke(rect, 0.0, Stroke::new(2.0, alpha(n.color, (0.5 + 0.5 * hover) * dim)), StrokeKind::Inside);
            }
            let badge = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(34.0, 34.0));
            theme::paint_badge(&p, badge, n.icon, if hub { theme::INK } else { n.color });
            p.text(pos2(rect.left() + 52.0, rect.center().y - 9.0), Align2::LEFT_CENTER, n.title, FontId::proportional(11.0), alpha(Color32::WHITE, dim));
            let line = live_line(state, n.id);
            p.text(
                pos2(rect.left() + 52.0, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                line,
                FontId::proportional(11.0),
                alpha(if hub { Color32::WHITE } else { theme::MUTED }, dim),
            );
            let resp = resp.on_hover_text(n.about);
            if n.go.is_some() && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = n.go;
                if matches!(n.id, "mail") {
                    state.settings_ui.tab = super::settings::Tab::Mail;
                } else if n.id == "busybar" {
                    state.settings_ui.tab = super::settings::Tab::BusyBar;
                } else if n.id == "claude" {
                    state.settings_ui.tab = super::settings::Tab::Mcp;
                } else if n.id == "repo" {
                    state.settings_ui.tab = super::settings::Tab::Updates;
                }
            }
        }
        for (mid, label, color, strength) in labels {
            let galley = p.layout_no_wrap(label.to_string(), FontId::proportional(11.0), alpha(theme::TEXT, 0.4 + 0.6 * strength));
            let bg = Rect::from_center_size(mid, galley.size() + vec2(12.0, 6.0));
            p.rect_filled(bg, 0.0, alpha(theme::INK, 0.92));
            p.rect_stroke(bg, 0.0, Stroke::new(2.0, alpha(color, 0.35 * strength)), StrokeKind::Inside);
            p.galley(bg.min + vec2(6.0, 3.0), galley, theme::TEXT);
        }
    });
    if let Some(section) = go {
        state.go(section);
    }
}

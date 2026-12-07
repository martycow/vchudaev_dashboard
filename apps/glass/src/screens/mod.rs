pub mod analytics;
pub mod applications;
pub mod cards;
pub mod compose;
pub mod overview;
pub mod publish;
pub mod site;

use crate::ui::alpha;
use bevy_egui::egui::{self, Color32, Pos2, Rect, Shape, Stroke, pos2};

/// A smooth line chart with a fading fill under it. Returns the plotted points.
pub fn curve(painter: &egui::Painter, rect: Rect, values: &[f64], color: Color32, width: f32, opacity: f32) -> Vec<Pos2> {
    if values.len() < 2 {
        return vec![];
    }
    let top = values.iter().cloned().fold(1.0_f64, f64::max);
    let at = |i: usize| pos2(rect.left() + rect.width() * i as f32 / (values.len() - 1) as f32, rect.bottom() - rect.height() * (values[i] / top) as f32 * 0.94);
    let knots: Vec<Pos2> = (0..values.len()).map(at).collect();
    // Catmull-Rom through the knots, kept inside the plot.
    let mut points = vec![];
    for i in 0..knots.len() - 1 {
        let p0 = knots[i.saturating_sub(1)];
        let (p1, p2) = (knots[i], knots[i + 1]);
        let p3 = knots[(i + 2).min(knots.len() - 1)];
        for s in 0..10 {
            let t = s as f32 / 10.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            points.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y).clamp(rect.top(), rect.bottom())));
        }
    }
    points.push(*knots.last().unwrap());
    let mut mesh = egui::Mesh::default();
    for p in &points {
        mesh.colored_vertex(*p, alpha(color, 0.42 * opacity));
        mesh.colored_vertex(pos2(p.x, rect.bottom()), alpha(color, 0.0));
    }
    for i in 0..points.len() as u32 - 1 {
        mesh.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        mesh.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(points, Stroke::new(width, alpha(color, opacity))));
    knots
}

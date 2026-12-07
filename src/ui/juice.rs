//! Small rewards for every action: sparks under the pointer, confetti, a screen shake.
//! egui draws above everything Bevy renders, so these are painted with egui too.

use super::theme::{self, PX};
use bevy_egui::egui::{self, Color32, LayerId, Order, Pos2, Rect, Vec2, pos2, vec2};

struct Particle {
    pos: Pos2,
    vel: Vec2,
    color: Color32,
    life: f32,
    max: f32,
    size: f32,
    gravity: f32,
}

#[derive(Default)]
pub struct Juice {
    parts: Vec<Particle>,
    shake: f32,
    seed: u32,
}

const COLORS: [Color32; 6] = [theme::YELLOW, theme::PINK, theme::TEAL, theme::GREEN, theme::VIOLET, theme::ORANGE];

impl Juice {
    fn rnd(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// A few pixels fly out from a click.
    pub fn sparks(&mut self, at: Pos2, color: Color32) {
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4 + self.rnd() * 0.5;
            let sp = 70.0 + self.rnd() * 90.0;
            self.parts.push(Particle { pos: at, vel: vec2(a.cos(), a.sin()) * sp, color, life: 0.32, max: 0.32, size: PX * 2.0, gravity: 260.0 });
        }
    }

    /// Confetti falls from the top of `rect`.
    pub fn confetti(&mut self, rect: Rect) {
        for _ in 0..90 {
            let x = rect.left() + self.rnd() * rect.width();
            let color = COLORS[(self.rnd() * 6.0) as usize % 6];
            let life = 1.6 + self.rnd() * 1.4;
            let vel = vec2((self.rnd() - 0.5) * 240.0, -80.0 - self.rnd() * 260.0);
            let y = rect.top() + 40.0 + self.rnd() * 60.0;
            let size = PX * (2.0 + (self.rnd() * 2.0).floor());
            self.parts.push(Particle { pos: pos2(x, y), vel, color, life, max: life, size, gravity: 420.0 });
        }
    }

    pub fn shake(&mut self) {
        self.shake = 1.0;
    }

    /// How far the whole layout is knocked off this frame.
    pub fn offset(&mut self, now: f64, dt: f32) -> Vec2 {
        self.shake = (self.shake - dt * 3.0).max(0.0);
        if self.shake <= 0.0 {
            return Vec2::ZERO;
        }
        let k = self.shake * self.shake * 7.0;
        vec2((((now * 73.0).sin() as f32) * k / PX).round() * PX, (((now * 59.0).cos() as f32) * k * 0.6 / PX).round() * PX)
    }

    pub fn paint(&mut self, ctx: &egui::Context, dt: f32) {
        if self.parts.is_empty() {
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, "juice".into()));
        for p in &mut self.parts {
            p.life -= dt;
            p.vel.y += p.gravity * dt;
            p.vel.x *= 1.0 - dt * 1.2;
            p.pos += p.vel * dt;
            let k = (p.life / p.max).clamp(0.0, 1.0);
            // Particles blink out instead of fading: no soft alpha in 16 bits.
            if k > 0.25 || (p.life * 30.0) as i32 % 2 == 0 {
                let at = pos2((p.pos.x / PX).round() * PX, (p.pos.y / PX).round() * PX);
                painter.rect_filled(Rect::from_min_size(at, Vec2::splat(p.size)), 0.0, p.color);
            }
        }
        self.parts.retain(|p| p.life > 0.0);
        ctx.request_repaint();
    }
}

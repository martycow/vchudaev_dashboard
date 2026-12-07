//! The animated backdrop, drawn by Bevy: large soft color blobs that drift
//! like an aurora, and a field of small twinkling lights.

use super::AppState;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

#[derive(Component)]
pub struct Blob {
    base: Vec2,
    size: f32,
    speed: f32,
    phase: f32,
    alpha: f32,
}

#[derive(Component)]
pub struct Spark {
    pos: Vec2,
    phase: f32,
    speed: f32,
    size: f32,
}

fn radial(size: u32, power: f32) -> Image {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let c = (size as f32 - 1.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let d = (((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt() / c).min(1.0);
            let a = (1.0 - d).powf(power);
            let a = a * a * (3.0 - 2.0 * a);
            data.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn(Camera2d);
    let soft = images.add(radial(256, 1.6));
    let dot = images.add(radial(32, 1.0));
    // (color, base position in window fractions, size, speed, alpha)
    let blobs = [
        ((0.45, 0.25, 1.00), (-0.34, 0.30), 0.95, 0.050, 0.50),
        ((1.00, 0.25, 0.60), (0.36, 0.34), 0.80, 0.041, 0.36),
        ((0.10, 0.75, 0.85), (0.30, -0.36), 0.90, 0.036, 0.34),
        ((1.00, 0.55, 0.20), (-0.40, -0.40), 0.62, 0.058, 0.24),
        ((0.25, 0.45, 1.00), (0.02, 0.02), 1.10, 0.027, 0.26),
        ((0.30, 0.95, 0.60), (0.48, 0.02), 0.50, 0.066, 0.16),
    ];
    for (i, (c, base, size, speed, alpha)) in blobs.into_iter().enumerate() {
        commands.spawn((
            Sprite { image: soft.clone(), color: Color::srgba(c.0, c.1, c.2, alpha), ..default() },
            Transform::from_xyz(0.0, 0.0, i as f32 * 0.01),
            Blob { base: Vec2::new(base.0, base.1), size, speed, phase: i as f32 * 1.7, alpha },
        ));
    }
    // A fixed pseudo-random spread, so the sky looks the same on every start.
    let mut seed = 0x2545F491u32;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % 10_000) as f32 / 10_000.0
    };
    for _ in 0..70 {
        let spark = Spark {
            pos: Vec2::new(rnd() - 0.5, rnd() - 0.5),
            phase: rnd() * 6.28,
            speed: 0.4 + rnd() * 1.4,
            size: 2.0 + rnd() * 4.0,
        };
        commands.spawn((
            Sprite { image: dot.clone(), color: Color::srgba(1.0, 1.0, 1.0, 0.0), ..default() },
            Transform::from_xyz(0.0, 0.0, 1.0),
            spark,
        ));
    }
}

pub fn animate(
    time: Res<Time>,
    state: Res<AppState>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut blobs: Query<(&Blob, &mut Transform, &mut Sprite), Without<Spark>>,
    mut sparks: Query<(&Spark, &mut Transform, &mut Sprite), Without<Blob>>,
) {
    let (w, h) = (window.width(), window.height());
    let t = if state.store.settings.animations { time.elapsed_secs() } else { 12.0 };
    let span = w.max(h);
    for (b, mut tf, mut sprite) in &mut blobs {
        let a = t * b.speed * 6.283 + b.phase;
        let drift = Vec2::new((a * 0.9).sin() * 0.13 + (a * 0.37).cos() * 0.06, (a * 0.7).cos() * 0.12);
        let p = (b.base + drift) * Vec2::new(w, h);
        tf.translation.x = p.x;
        tf.translation.y = p.y;
        let pulse = 1.0 + 0.10 * (a * 1.3).sin();
        sprite.custom_size = Some(Vec2::splat(span * b.size * pulse));
        sprite.color.set_alpha(b.alpha * (0.85 + 0.15 * (a * 0.8).cos()));
    }
    for (s, mut tf, mut sprite) in &mut sparks {
        let rise = (t * 0.006 * s.speed + s.pos.y + 0.5).rem_euclid(1.0) - 0.5;
        tf.translation.x = (s.pos.x + (t * 0.05 * s.speed + s.phase).sin() * 0.01) * w;
        tf.translation.y = rise * h;
        sprite.custom_size = Some(Vec2::splat(s.size));
        sprite.color.set_alpha(0.10 + 0.30 * (0.5 + 0.5 * (t * s.speed + s.phase).sin()));
    }
}

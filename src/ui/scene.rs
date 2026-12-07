//! Everything Bevy draws itself: the pixel-art backdrop behind the UI, the 3D
//! deploy pipeline that is rendered into a small texture, and the sound effects.

use super::AppState;
use crate::deploy::StageState;
use bevy::asset::RenderAssetUsages;
use bevy::audio::Volume;
use bevy::camera::RenderTarget;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiTextureHandle, PrimaryEguiContext};
use std::sync::Arc;

/// Window points per backdrop pixel.
const ART: f32 = 4.0;
pub const VIEW_W: u32 = 480;
pub const VIEW_H: u32 = 270;

// ---------------------------------------------------------------- backdrop

#[derive(Resource)]
pub struct Backdrop {
    image: Handle<Image>,
    sprite: Entity,
    size: UVec2,
    last: f32,
}

fn blank(w: u32, h: u32) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[13, 11, 30, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0xC2B2_AE3D);
    h ^ (h >> 13)
}

const BAYER: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
const SKY: [[u8; 3]; 7] = [[10, 8, 26], [20, 14, 52], [38, 20, 84], [72, 28, 112], [136, 44, 124], [214, 84, 116], [255, 158, 92]];

/// Paints one frame of the backdrop: a dithered dusk sky, stars, a moon,
/// two mountain ranges, a skyline and a perspective grid.
fn paint_backdrop(buf: &mut [u8], w: i32, h: i32, t: f32) {
    let horizon = (h as f32 * 0.70) as i32;
    let moon = (w as f32 * 0.80, h as f32 * 0.24, (h as f32 * 0.10).max(10.0));
    let ridge = |x: f32, scale: f32, seed: f32| ((x * 0.021 * scale + seed).sin() * 0.5 + (x * 0.057 * scale + seed * 2.3).sin() * 0.3 + (x * 0.13 * scale + seed).sin() * 0.2) * 0.5 + 0.5;
    let shooting = {
        let cycle = (t / 7.0).floor();
        let k = t / 7.0 - cycle;
        let sx = (hash(cycle as i32, 3) % (w as u32).max(1)) as f32;
        (k < 0.12).then(|| (sx - k * 500.0, 8.0 + k * 260.0))
    };
    for y in 0..h {
        for x in 0..w {
            let b = BAYER[(y & 3) as usize][(x & 3) as usize] / 16.0;
            let mut c: [u8; 3];
            if y < horizon {
                let f = (y as f32 / horizon as f32).powf(1.5) * 6.0;
                let i = (f.floor() as usize).min(5);
                c = if f - i as f32 > b { SKY[i + 1] } else { SKY[i] };
                // Stars, sparser near the horizon.
                let hsh = hash(x, y);
                if hsh % 211 == 0 && (y as f32) < horizon as f32 * 0.8 {
                    let tw = ((t * (0.6 + (hsh >> 8 & 7) as f32 * 0.25) + (hsh >> 12 & 63) as f32).sin() + 1.0) * 0.5;
                    if tw > 0.35 {
                        let v = (150.0 + 105.0 * tw) as u8;
                        c = [v, v, (v as f32 * 0.9) as u8 + 20];
                    }
                }
                // Moon with a dithered shadow and craters.
                let (dx, dy) = (x as f32 - moon.0, y as f32 - moon.1);
                let d = (dx * dx + dy * dy).sqrt();
                if d < moon.2 {
                    let shade = ((dx - moon.2 * 0.45).powi(2) + (dy + moon.2 * 0.25).powi(2)).sqrt() / moon.2;
                    c = if shade > 1.0 + b * 0.35 { [200, 170, 190] } else { [255, 240, 214] };
                    if hash((x - moon.0 as i32) / 3, (y - moon.1 as i32) / 3) % 7 == 0 {
                        c = [222, 196, 190];
                    }
                } else if d < moon.2 + 6.0 && b > (d - moon.2) / 6.0 + 0.35 {
                    c = [c[0].saturating_add(40), c[1].saturating_add(30), c[2].saturating_add(40)];
                }
                if let Some((sx, sy)) = shooting {
                    let (px, py) = (x as f32 - sx, y as f32 - sy);
                    if (py - px * -0.52).abs() < 0.8 && (0.0..14.0).contains(&px) {
                        c = [255, 255, 230];
                    }
                }
                // Far and near mountains, each on its own parallax speed.
                let far = horizon as f32 - 8.0 - ridge(x as f32 + t * 1.2, 1.0, 1.7) * h as f32 * 0.20;
                if y as f32 > far {
                    c = if (y as f32 - far) < 3.0 && b > 0.5 { [96, 44, 128] } else { [58, 26, 96] };
                }
                let near = horizon as f32 - 2.0 - ridge(x as f32 + t * 3.0, 1.8, 4.1) * h as f32 * 0.11;
                if y as f32 > near {
                    c = [30, 14, 60];
                }
                // Skyline: blocks of buildings with blinking windows.
                let bx = (x as f32 + t * 5.0) as i32;
                let block = bx.div_euclid(9);
                let bh = 4 + (hash(block, 77) % 22) as i32;
                let top = horizon - bh;
                if hash(block, 5) % 3 != 0 && y >= top && bx.rem_euclid(9) < 8 {
                    c = [16, 9, 36];
                    let (wx, wy) = (bx.rem_euclid(9), y - top);
                    if wx % 2 == 1 && wy % 3 == 1 && wy < bh - 1 {
                        let wh = hash(block * 16 + wx, wy);
                        let on = wh % 5 < 2 && ((t * 0.15 + (wh >> 6 & 31) as f32).sin() > -0.6);
                        if on {
                            c = if wh % 7 == 0 { [120, 230, 240] } else { [255, 214, 110] };
                        }
                    }
                }
            } else {
                // The grid floor.
                let depth = (y - horizon) as f32 + 0.6;
                let z = 26.0 / depth;
                let wx = (x as f32 - w as f32 * 0.5) * z * 0.06;
                let line_z = ((z * 2.2 + t * 0.9).fract()) < (0.10 + 0.004 * depth).min(0.22);
                let line_x = (wx - wx.floor()) < 0.05 * z.max(0.9);
                let fade = (depth / (h - horizon) as f32).clamp(0.0, 1.0);
                c = if depth < 1.5 {
                    [255, 196, 120]
                } else if line_z || line_x {
                    if fade + b * 0.4 > 0.45 { [150, 50, 130] } else { [90, 34, 104] }
                } else if fade < b * 0.5 {
                    [44, 18, 70]
                } else {
                    [18, 10, 40]
                };
            }
            let i = ((y * w + x) * 4) as usize;
            buf[i] = c[0];
            buf[i + 1] = c[1];
            buf[i + 2] = c[2];
            buf[i + 3] = 255;
        }
    }
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut egui_settings: ResMut<EguiGlobalSettings>) {
    // The UI belongs to the 2D camera only, so the 3D camera can render into a texture.
    egui_settings.auto_create_primary_context = false;
    commands.spawn((Camera2d, PrimaryEguiContext));
    let image = images.add(blank(8, 8));
    let sprite = commands.spawn((Sprite { image: image.clone(), ..default() }, Transform::from_xyz(0.0, 0.0, -10.0))).id();
    commands.insert_resource(Backdrop { image, sprite, size: UVec2::ZERO, last: -1.0 });
}

pub fn animate_backdrop(
    time: Res<Time>,
    state: Res<AppState>,
    mut backdrop: ResMut<Backdrop>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: Query<&mut Sprite>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let Ok(window) = windows.single() else { return };
    let size = UVec2::new((window.width() / ART).ceil() as u32, (window.height() / ART).ceil() as u32).max(UVec2::splat(8));
    let resized = size != backdrop.size;
    let t = time.elapsed_secs();
    let moving = state.store.settings.animations;
    // Twelve frames a second is plenty for pixel art and keeps the CPU idle.
    if !resized && (!moving || t - backdrop.last < 1.0 / 12.0) {
        return;
    }
    if resized {
        backdrop.image = images.add(blank(size.x, size.y));
        backdrop.size = size;
        if let Ok(mut sprite) = sprites.get_mut(backdrop.sprite) {
            sprite.image = backdrop.image.clone();
            sprite.custom_size = Some(size.as_vec2() * ART);
        }
    }
    backdrop.last = t;
    if let Some(mut image) = images.get_mut(&backdrop.image)
        && let Some(data) = image.data.as_mut()
    {
        paint_backdrop(data, size.x as i32, size.y as i32, if moving { t } else { 0.0 });
    }
}

// ---------------------------------------------------------------- 3D deploy pipeline

#[derive(Resource)]
pub struct Pipeline3d {
    camera: Entity,
    package: Entity,
    pedestals: [Handle<StandardMaterial>; 6],
    rails: [Handle<StandardMaterial>; 5],
    last: [StageState; 6],
    pos: Vec3,
    angle: f32,
    look: Vec3,
    shake: f32,
    fireworks: f32,
}

#[derive(Component)]
pub struct Model(usize);

#[derive(Component)]
pub struct Spin(f32);

#[derive(Component)]
pub struct Bit {
    vel: Vec3,
    life: f32,
    max: f32,
}

fn station(i: usize) -> Vec3 {
    Vec3::new(i as f32 * 4.4 - 11.0, 0.0, (i as f32 * 1.25).sin() * 2.2)
}

const STATION_COLORS: [(f32, f32, f32); 6] = [(1.0, 0.36, 0.66), (0.59, 0.43, 1.0), (0.33, 0.59, 1.0), (1.0, 0.63, 0.25), (0.25, 0.88, 0.59), (0.16, 0.82, 0.86)];

fn flat(materials: &mut Assets<StandardMaterial>, c: Color, glow: f32) -> Handle<StandardMaterial> {
    let l = c.to_linear();
    materials.add(StandardMaterial {
        base_color: c,
        emissive: LinearRgba::rgb(l.red * glow, l.green * glow, l.blue * glow),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    })
}

fn grid_texture() -> Image {
    let n = 32u32;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let line = x == 0 || y == 0;
            data.extend_from_slice(if line { &[236, 76, 176, 255] } else { &[16, 10, 40, 255] });
        }
    }
    let mut image = Image::new(
        Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

pub fn setup_pipeline(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut contexts: EguiContexts,
    mut state: ResMut<AppState>,
) {
    if std::env::var("VSM_NO_3D").is_ok() {
        return;
    }
    let mut target = Image::new_target_texture(VIEW_W, VIEW_H, TextureFormat::Rgba8UnormSrgb, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    target.sampler = ImageSampler::nearest();
    let target = images.add(target);
    state.deploy_texture = Some(contexts.add_image(EguiTextureHandle::Strong(target.clone())));

    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera { order: -1, is_active: false, clear_color: ClearColorConfig::Custom(Color::srgb_u8(12, 8, 30)), ..default() },
            RenderTarget::Image(target.into()),
            Msaa::Off,
            // Fog hides the far floor, where the grid would turn into noise.
            DistanceFog { color: Color::srgb_u8(12, 8, 30), falloff: FogFalloff::Linear { start: 16.0, end: 46.0 }, ..default() },
            Transform::from_xyz(0.0, 8.0, 16.0).looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .id();
    commands.spawn((DirectionalLight { illuminance: 9000.0, ..default() }, Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((DirectionalLight { illuminance: 2500.0, color: Color::srgb(0.7, 0.5, 1.0), ..default() }, Transform::from_xyz(-6.0, 4.0, -8.0).looking_at(Vec3::ZERO, Vec3::Y)));

    // Floor with a neon grid.
    let grid = images.add(grid_texture());
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(120.0, 120.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(grid.clone()),
            emissive_texture: Some(grid),
            emissive: LinearRgba::rgb(0.22, 0.22, 0.22),
            uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(60.0)),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })),
        Transform::from_xyz(0.0, -0.21, 0.0),
    ));
    // Far stars.
    let star = meshes.add(Cuboid::new(0.18, 0.18, 0.18));
    let star_mat = flat(&mut materials, Color::srgb(1.0, 0.95, 0.8), 3.0);
    for i in 0..90 {
        let h = hash(i, 9);
        let a = (h % 6283) as f32 / 1000.0;
        let r = 34.0 + (h >> 8 & 15) as f32;
        commands.spawn((Mesh3d(star.clone()), MeshMaterial3d(star_mat.clone()), Transform::from_xyz(a.cos() * r, 4.0 + (h >> 14 & 31) as f32 * 0.7, a.sin() * r)));
    }

    let hexagon = meshes.add(Cylinder::new(1.25, 0.4).mesh().resolution(6));
    let white = flat(&mut materials, Color::srgb(0.96, 0.94, 0.88), 0.15);
    let dark = flat(&mut materials, Color::srgb(0.10, 0.08, 0.20), 0.0);
    let cube = |m: &mut Assets<Mesh>, x: f32, y: f32, z: f32| m.add(Cuboid::new(x, y, z));
    let pedestals: [Handle<StandardMaterial>; 6] = std::array::from_fn(|_| flat(&mut materials, Color::srgb(0.25, 0.22, 0.45), 0.0));
    for i in 0..6 {
        let at = station(i);
        let (r, g, b) = STATION_COLORS[i];
        let tint = flat(&mut materials, Color::srgb(r, g, b), 0.35);
        commands.spawn((Mesh3d(hexagon.clone()), MeshMaterial3d(pedestals[i].clone()), Transform::from_translation(at)));
        let mut model = commands.spawn((Model(i), Transform::from_translation(at + Vec3::Y * 1.3), Visibility::default()));
        model.with_children(|p| match i {
            // This Mac: a laptop.
            0 => {
                p.spawn((Mesh3d(cube(&mut meshes, 1.3, 0.1, 0.9)), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, -0.4, 0.1)));
                p.spawn((Mesh3d(cube(&mut meshes, 1.3, 0.9, 0.08)), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, 0.05, -0.38).with_rotation(Quat::from_rotation_x(-0.25))));
                p.spawn((Mesh3d(cube(&mut meshes, 1.1, 0.7, 0.02)), MeshMaterial3d(tint.clone()), Transform::from_xyz(0.0, 0.05, -0.32).with_rotation(Quat::from_rotation_x(-0.25))));
            }
            // GitHub: a faceted planet with a ring of repos.
            1 => {
                p.spawn((Mesh3d(meshes.add(Sphere::new(0.62).mesh().ico(0).unwrap())), MeshMaterial3d(tint.clone())));
                for k in 0..4 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_2;
                    p.spawn((Mesh3d(cube(&mut meshes, 0.22, 0.22, 0.22)), MeshMaterial3d(white.clone()), Transform::from_xyz(a.cos() * 1.0, 0.0, a.sin() * 1.0)));
                }
            }
            // Actions: two gears.
            2 => {
                for (x, y, s, dir) in [(-0.3, 0.1, 1.0, 1.0), (0.48, -0.32, 0.62, -1.6)] {
                    p.spawn((Spin(dir), Transform::from_xyz(x, y, 0.0).with_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_x(1.5708)), Visibility::default())).with_children(|g| {
                        g.spawn((Mesh3d(meshes.add(Torus::new(0.26, 0.5).mesh().minor_resolution(4).major_resolution(8))), MeshMaterial3d(tint.clone())));
                        for k in 0..8 {
                            let a = k as f32 * std::f32::consts::FRAC_PI_4;
                            g.spawn((Mesh3d(cube(&mut meshes, 0.2, 0.2, 0.2)), MeshMaterial3d(white.clone()), Transform::from_xyz(a.cos() * 0.6, 0.0, a.sin() * 0.6).with_rotation(Quat::from_rotation_y(-a))));
                        }
                    });
                }
            }
            // The deploy branch: a stack of crates.
            3 => {
                for (x, y, z, s) in [(-0.3, -0.25, 0.0, 0.6), (0.35, -0.25, 0.1, 0.6), (0.0, 0.33, 0.05, 0.55)] {
                    p.spawn((Mesh3d(cube(&mut meshes, s, s, s)), MeshMaterial3d(tint.clone()), Transform::from_xyz(x, y, z)));
                    p.spawn((Mesh3d(cube(&mut meshes, s + 0.04, 0.1, s + 0.04)), MeshMaterial3d(white.clone()), Transform::from_xyz(x, y, z)));
                }
            }
            // Raspberry Pi: a board with chips and pins.
            4 => {
                p.spawn((Mesh3d(cube(&mut meshes, 1.5, 0.1, 1.0)), MeshMaterial3d(tint.clone()), Transform::from_xyz(0.0, -0.2, 0.0)));
                p.spawn((Mesh3d(cube(&mut meshes, 0.4, 0.12, 0.4)), MeshMaterial3d(dark.clone()), Transform::from_xyz(-0.1, -0.1, 0.0)));
                p.spawn((Mesh3d(cube(&mut meshes, 0.3, 0.26, 0.36)), MeshMaterial3d(white.clone()), Transform::from_xyz(0.55, -0.03, 0.2)));
                p.spawn((Mesh3d(cube(&mut meshes, 0.3, 0.26, 0.3)), MeshMaterial3d(white.clone()), Transform::from_xyz(0.55, -0.03, -0.25)));
                p.spawn((Mesh3d(cube(&mut meshes, 1.1, 0.14, 0.1)), MeshMaterial3d(dark.clone()), Transform::from_xyz(-0.1, -0.08, -0.42)));
            }
            // vchudaev.dev: a globe with an orbit.
            _ => {
                p.spawn((Mesh3d(meshes.add(Sphere::new(0.6).mesh().ico(1).unwrap())), MeshMaterial3d(tint.clone())));
                p.spawn((Mesh3d(meshes.add(Torus::new(0.86, 0.94).mesh().minor_resolution(4).major_resolution(12))), MeshMaterial3d(white.clone()), Transform::from_rotation(Quat::from_rotation_z(0.5))));
            }
        });
    }
    let rails: [Handle<StandardMaterial>; 5] = std::array::from_fn(|_| flat(&mut materials, Color::srgb(0.2, 0.17, 0.4), 0.0));
    for i in 0..5 {
        let (a, b) = (station(i), station(i + 1));
        let d = b - a;
        commands.spawn((
            Mesh3d(cube(&mut meshes, d.length() - 2.4, 0.08, 0.3)),
            MeshMaterial3d(rails[i].clone()),
            Transform::from_translation((a + b) / 2.0).with_rotation(Quat::from_rotation_y(-d.z.atan2(d.x))),
        ));
    }
    let package = commands
        .spawn((Mesh3d(cube(&mut meshes, 0.5, 0.5, 0.5)), MeshMaterial3d(flat(&mut materials, Color::srgb(1.0, 0.84, 0.3), 2.5)), Transform::from_translation(station(0) + Vec3::Y * 3.0)))
        .with_children(|p| {
            p.spawn(PointLight { intensity: 220_000.0, range: 9.0, color: Color::srgb(1.0, 0.85, 0.4), ..default() });
        })
        .id();
    // A pool of particles, reused.
    let bit = cube(&mut meshes, 0.14, 0.14, 0.14);
    let bit_mats: Vec<_> = [(1.0, 0.84, 0.3), (0.25, 0.88, 0.59), (1.0, 0.36, 0.66), (0.16, 0.82, 0.86), (1.0, 0.36, 0.39)]
        .into_iter()
        .map(|(r, g, b)| flat(&mut materials, Color::srgb(r, g, b), 3.0))
        .collect();
    for i in 0..260 {
        commands.spawn((
            Bit { vel: Vec3::ZERO, life: 0.0, max: 1.0 },
            Mesh3d(bit.clone()),
            MeshMaterial3d(bit_mats[i % bit_mats.len()].clone()),
            Transform::from_scale(Vec3::ZERO),
        ));
    }
    commands.insert_resource(Pipeline3d {
        camera,
        package,
        pedestals,
        rails,
        last: [StageState::Waiting; 6],
        pos: station(0) + Vec3::Y * 3.0,
        angle: 0.6,
        look: station(0),
        shake: 0.0,
        fireworks: 0.0,
    });
}

fn burst(bits: &mut Query<(&mut Bit, &mut Transform), Without<Model>>, at: Vec3, count: usize, power: f32, seed: u32) {
    let mut left = count;
    for (n, (mut bit, mut tf)) in bits.iter_mut().enumerate() {
        if left == 0 {
            break;
        }
        if bit.life > 0.0 {
            continue;
        }
        let h = hash(n as i32, seed as i32);
        let a = (h % 6283) as f32 / 1000.0;
        let up = 0.3 + (h >> 13 & 255) as f32 / 255.0;
        let sp = power * (0.5 + (h >> 21 & 127) as f32 / 127.0);
        bit.vel = Vec3::new(a.cos() * sp, up * power * 1.6, a.sin() * sp);
        bit.max = 0.7 + (h >> 5 & 63) as f32 / 63.0;
        bit.life = bit.max;
        tf.translation = at;
        left -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn animate_pipeline(
    time: Res<Time>,
    mut state: ResMut<AppState>,
    mut pipe: ResMut<Pipeline3d>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &GlobalTransform), (Without<Model>, Without<Bit>, Without<Spin>)>,
    mut models: Query<(&Model, &mut Transform), (Without<Bit>, Without<Spin>)>,
    mut spins: Query<(&Spin, &mut Transform), (Without<Bit>, Without<Model>)>,
    mut bits: Query<(&mut Bit, &mut Transform), Without<Model>>,
    mut others: Query<&mut Transform, (Without<Model>, Without<Bit>, Without<Spin>, Without<Camera>)>,
) {
    let state = &mut *state;
    let Ok((mut camera, mut cam_tf, cam_gt)) = cameras.get_mut(pipe.camera) else { return };
    let Some(run) = state.deploy.as_ref().filter(|r| r.open) else {
        camera.is_active = false;
        return;
    };
    if !camera.is_active {
        // A new showing: put everything back to the start.
        camera.is_active = true;
        pipe.last = [StageState::Waiting; 6];
        pipe.pos = station(0) + Vec3::new(-3.0, 3.0, 0.0);
        pipe.look = station(0);
        pipe.fireworks = 0.0;
    }
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let now = state.now;

    // React to stage changes.
    for i in 0..6 {
        let (was, is) = (pipe.last[i], run.states[i]);
        if was == is {
            continue;
        }
        pipe.last[i] = is;
        match is {
            StageState::Done => {
                burst(&mut bits, station(i) + Vec3::Y * 1.4, 26, 3.2, (t * 1000.0) as u32 + i as u32);
                state.sfx.push(if i == 5 { Sfx::Fanfare } else { Sfx::Coin });
            }
            StageState::Failed => {
                burst(&mut bits, station(i) + Vec3::Y * 1.4, 40, 4.5, (t * 1000.0) as u32);
                pipe.shake = 1.0;
                state.sfx.push(Sfx::Error);
            }
            StageState::Running => state.sfx.push(Sfx::Whoosh),
            _ => {}
        }
    }

    // Pedestals and rails show the state.
    for i in 0..6 {
        let pulse = (t * 6.0).sin() * 0.5 + 0.5;
        let (c, glow) = match run.states[i] {
            StageState::Waiting => (Color::srgb(0.25, 0.22, 0.45), 0.0),
            StageState::Running => (Color::srgb(1.0, 0.84, 0.3), 0.6 + 1.6 * pulse),
            StageState::Done => (Color::srgb(0.25, 0.88, 0.59), 1.4),
            StageState::Failed => (Color::srgb(1.0, 0.3, 0.35), 1.0 + 1.5 * pulse),
            StageState::Skipped => (Color::srgb(0.4, 0.4, 0.5), 0.1),
        };
        if let Some(mut m) = materials.get_mut(&pipe.pedestals[i]) {
            let l = c.to_linear();
            m.base_color = c;
            m.emissive = LinearRgba::rgb(l.red * glow, l.green * glow, l.blue * glow);
        }
        if i < 5
            && let Some(mut m) = materials.get_mut(&pipe.rails[i])
        {
            let lit = matches!(run.states[i + 1], StageState::Done);
            let flowing = run.states[i + 1] == StageState::Running;
            let g = if lit { 1.2 } else if flowing { 0.4 + pulse } else { 0.0 };
            m.emissive = LinearRgba::rgb(0.16 * g + 0.5 * g * flowing as u8 as f32, 0.82 * g, 0.86 * g);
        }
    }

    // Where the package wants to be.
    let cur = run.current();
    let since = (now - run.changed[cur]) as f32;
    let hover = Vec3::Y * (2.3 + (t * 3.0).sin() * 0.15);
    let goal = match run.states[cur] {
        StageState::Running if cur > 0 => {
            // It flies half of the way at once and creeps on while the stage works.
            let k = 0.45 + 0.4 * (1.0 - (-since / 25.0).exp());
            station(cur - 1).lerp(station(cur), k) + hover + Vec3::Y * (k * std::f32::consts::PI).sin() * 1.2
        }
        StageState::Failed => station(cur) + Vec3::Y * 0.6,
        _ => station(cur) + hover,
    };
    let before = pipe.pos;
    pipe.pos = before.lerp(goal, 1.0 - (-dt * 3.2).exp());
    if let Ok(mut tf) = others.get_mut(pipe.package) {
        tf.translation = pipe.pos;
        tf.rotation = Quat::from_euler(EulerRot::YXZ, t * 2.2, t * 1.3, 0.0);
        let s = 1.0 + (t * 8.0).sin() * 0.08;
        tf.scale = Vec3::splat(if run.failed() { 0.7 } else { s });
    }
    // A trail while it moves.
    if (pipe.pos - before).length() > dt * 0.6 {
        burst(&mut bits, pipe.pos, 1, 0.5, (t * 6000.0) as u32);
    }
    if run.success() {
        pipe.fireworks -= dt;
        if pipe.fireworks <= 0.0 && now - run.finished.unwrap_or(now) < 6.0 {
            pipe.fireworks = 0.35;
            let h = hash((t * 100.0) as i32, 1);
            let at = station(5) + Vec3::new((h % 9) as f32 - 6.0, 3.5 + (h >> 4 & 3) as f32, (h >> 8 & 7) as f32 - 3.5);
            burst(&mut bits, at, 30, 4.0, h);
        }
    }

    for (model, mut tf) in &mut models {
        let i = model.0;
        let active = run.states[i] == StageState::Running;
        tf.translation = station(i) + Vec3::Y * (1.3 + (t * 1.6 + i as f32).sin() * 0.12 + if active { (t * 9.0).sin().abs() * 0.18 } else { 0.0 });
        tf.rotation = Quat::from_rotation_y(t * if active { 1.6 } else { 0.35 } + i as f32);
        let born = ((now - run.started) as f32 * 2.2 - i as f32 * 0.35).clamp(0.0, 1.0);
        tf.scale = Vec3::splat(super::theme::ease_back(born));
    }
    let building = run.states[2] == StageState::Running;
    for (spin, mut tf) in &mut spins {
        tf.rotate_local_y(dt * spin.0 * if building { 4.0 } else { 0.5 });
    }
    for (mut bit, mut tf) in &mut bits {
        if bit.life <= 0.0 {
            continue;
        }
        bit.life -= dt;
        bit.vel.y -= 7.0 * dt;
        let v = bit.vel;
        tf.translation += v * dt;
        if tf.translation.y < 0.0 {
            tf.translation.y = 0.0;
            bit.vel.y = -bit.vel.y * 0.45;
        }
        tf.scale = Vec3::splat((bit.life / bit.max).clamp(0.0, 1.0));
        tf.rotate_y(dt * 5.0);
    }

    // The camera circles the package; at the end it pulls back to show the whole line.
    pipe.shake = (pipe.shake - dt * 2.5).max(0.0);
    let done = run.finished.is_some();
    pipe.angle += dt * if done { 0.35 } else { 0.12 };
    let (focus, dist, height) = if done && !run.failed() { (Vec3::new(0.0, 0.8, 0.0), 19.0, 8.5) } else { (pipe.pos * Vec3::new(1.0, 0.35, 1.0), 11.5, 5.6) };
    pipe.look = pipe.look.lerp(focus, 1.0 - (-dt * 2.0).exp());
    let a = 0.5 + (pipe.angle).sin() * 0.55 + if done { pipe.angle } else { 0.0 };
    let jitter = Vec3::new((t * 61.0).sin(), (t * 47.0).cos(), 0.0) * pipe.shake * 0.35;
    let eye = pipe.look + Vec3::new(a.sin() * dist, height, a.cos() * dist) + jitter;
    cam_tf.translation = cam_tf.translation.lerp(eye, 1.0 - (-dt * 2.5).exp());
    *cam_tf = cam_tf.looking_at(pipe.look + Vec3::Y * 0.8, Vec3::Y);

    // Station positions on the picture, for the labels the UI draws over it.
    for i in 0..6 {
        state.deploy_labels[i] = camera
            .world_to_viewport(cam_gt, station(i) + Vec3::Y * 2.6)
            .ok()
            .map(|p| (p.x / VIEW_W as f32, p.y / VIEW_H as f32))
            .filter(|_| (cam_gt.translation() - station(i)).dot(*cam_gt.forward()) < 0.0);
    }
}

// ---------------------------------------------------------------- sound

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Click,
    Select,
    Coin,
    Whoosh,
    Ok,
    Error,
    Fanfare,
}

#[derive(Resource)]
pub struct SfxBank(Vec<(Sfx, Handle<AudioSource>)>);

/// A tiny chip-tune voice: square waves with a decay, as a WAV file in memory.
fn wav(notes: &[(f32, f32)], duty: f32, slide: f32) -> AudioSource {
    let rate = 22_050u32;
    let mut pcm: Vec<i16> = vec![];
    for (freq, dur) in notes {
        let n = (dur * rate as f32) as usize;
        let mut phase = 0.0f32;
        for i in 0..n {
            let k = i as f32 / n as f32;
            let f = freq * (1.0 + slide * k);
            phase = (phase + f / rate as f32).fract();
            let wave = if *freq <= 0.0 { 0.0 } else if phase < duty { 1.0 } else { -1.0 };
            let env = (1.0 - k).powf(1.4) * (i as f32 / 40.0).min(1.0);
            // Four-bit volume steps give the grit of an old sound chip.
            let env = (env * 15.0).round() / 15.0;
            pcm.push((wave * env * 9000.0) as i16);
        }
    }
    let bytes = pcm.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    AudioSource { bytes: Arc::from(out) }
}

pub fn setup_sfx(mut commands: Commands, mut sounds: ResMut<Assets<AudioSource>>) {
    let bank = vec![
        (Sfx::Click, wav(&[(880.0, 0.035)], 0.5, -0.3)),
        (Sfx::Select, wav(&[(660.0, 0.04), (990.0, 0.06)], 0.25, 0.0)),
        (Sfx::Coin, wav(&[(988.0, 0.07), (1319.0, 0.22)], 0.5, 0.0)),
        (Sfx::Whoosh, wav(&[(220.0, 0.18)], 0.125, 2.2)),
        (Sfx::Ok, wav(&[(523.0, 0.07), (659.0, 0.07), (784.0, 0.16)], 0.5, 0.0)),
        (Sfx::Error, wav(&[(196.0, 0.12), (0.0, 0.03), (147.0, 0.26)], 0.5, -0.15)),
        (Sfx::Fanfare, wav(&[(523.0, 0.1), (659.0, 0.1), (784.0, 0.1), (1047.0, 0.16), (784.0, 0.1), (1047.0, 0.42)], 0.5, 0.0)),
    ];
    commands.insert_resource(SfxBank(bank.into_iter().map(|(k, s)| (k, sounds.add(s))).collect()));
}

pub fn play_sfx(mut commands: Commands, mut state: ResMut<AppState>, bank: Res<SfxBank>) {
    if state.sfx.is_empty() {
        return;
    }
    let queue: Vec<Sfx> = state.sfx.drain(..).collect();
    if !state.store.settings.sound {
        return;
    }
    let volume = state.store.settings.sound_volume.clamp(0.0, 1.0);
    let mut played: Vec<Sfx> = vec![];
    for s in queue {
        if played.contains(&s) {
            continue;
        }
        played.push(s);
        if let Some((_, handle)) = bank.0.iter().find(|(k, _)| *k == s) {
            commands.spawn((AudioPlayer::new(handle.clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume))));
        }
    }
}

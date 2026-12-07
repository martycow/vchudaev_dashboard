//! The deploy animation: a small warehouse.
//!
//! One publish is one parcel. Each stage of the real pipeline is a step on the floor:
//!
//! | Stage | Real step | On the floor |
//! |---|---|---|
//! | 0 Commit | git commit | the item rides the belt and drops into a box, the box closes |
//! | 1 Push | git push | the box rides to the labeler and gets its label |
//! | 2 Build | GitHub Actions | the box stands in the scanner gate while the build runs |
//! | 3 Deploy branch | dist goes to the deploy branch | a worker moves the box to the second belt |
//! | 4 Pull | the Pi timer pulls | the box goes on a cart, the cart rolls to the van |
//! | 5 Live | nginx serves it | the doors close and the van drives away |
//!
//! The whole scene is a function of one number, the phase (0.0 to 6.0). The phase
//! follows the stage states, so the picture can never get out of step with the run.
//! The scene renders to a small texture, which the Publish section shows.

use super::AppState;
use super::scene::{Sfx, VIEW_H, VIEW_W};
use crate::deploy::StageState;
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy_egui::{EguiContexts, EguiTextureHandle};
use std::f32::consts::PI;

// ---- the floor plan

const BELT_Y: f32 = 0.9;
const BOX: f32 = 0.7;
const BOX_Y: f32 = BELT_Y + BOX / 2.0;
const A_Z: f32 = -1.5;
const B_Z: f32 = 1.5;
const A_START: f32 = -13.0;
const PACK_X: f32 = -9.5;
const LABEL_X: f32 = -6.5;
const SCAN_X: f32 = -3.5;
const A_END: f32 = -1.6;
const B_START: f32 = 1.6;
const B_END: f32 = 6.4;
const CART_START: f32 = 8.0;
const CART_END: f32 = 11.0;
const CART_BED: f32 = 0.56;
const VAN_X: f32 = 14.3;
const VAN_REAR: f32 = VAN_X - 1.7;

/// Where the status lamp of each stage stands. The UI puts the stage names over these points.
const LAMPS: [Vec3; 6] = [
    Vec3::new(PACK_X, 2.7, A_Z - 1.0),
    Vec3::new(LABEL_X, 2.9, A_Z - 1.0),
    Vec3::new(SCAN_X, 3.1, A_Z),
    Vec3::new(0.0, 2.7, -1.2),
    Vec3::new(CART_START + 1.4, 2.6, B_Z + 1.3),
    Vec3::new(VAN_REAR - 0.4, 3.2, B_Z + 1.4),
];

#[derive(Component)]
pub struct WarehouseCam;

#[derive(Component)]
pub struct Dust {
    vel: Vec3,
    life: f32,
    max: f32,
}

struct Worker {
    root: Entity,
    arms: [Entity; 2],
    legs: [Entity; 2],
}

#[derive(Resource)]
pub struct Warehouse {
    camera: Entity,
    item: Entity,
    parcel: Entity,
    flaps: [Entity; 2],
    label: Entity,
    stamp: Entity,
    scan_light: Handle<StandardMaterial>,
    mover: Worker,
    loader: Worker,
    cart: Entity,
    van: Entity,
    doors: [Entity; 2],
    slats_a: Vec<Entity>,
    slats_b: Vec<Entity>,
    lamps: [Handle<StandardMaterial>; 6],
    last: [StageState; 6],
    phase: f32,
    look: Vec3,
    angle: f32,
    shake: f32,
    fireworks: f32,
}

fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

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

/// Concrete tiles with a thin joint line.
fn floor_texture() -> Image {
    let n = 32u32;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let joint = x == 0 || y == 0;
            let speck = hash(x as i32, y as i32) % 11 == 0;
            let c: [u8; 4] = if joint { [30, 34, 54, 255] } else if speck { [60, 66, 94, 255] } else { [52, 58, 86, 255] };
            data.extend_from_slice(&c);
        }
    }
    let mut image = Image::new(Extent3d { width: n, height: n, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

// ---- motion helpers

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 0 before `a`, 1 after `b`, smooth between.
fn ramp(x: f32, a: f32, b: f32) -> f32 {
    smooth((x - a) / (b - a))
}

fn arc(from: Vec3, to: Vec3, k: f32, height: f32) -> Vec3 {
    from.lerp(to, k) + Vec3::Y * (k * PI).sin() * height
}

fn cart_x(p: f32) -> f32 {
    CART_START + (CART_END - CART_START) * ramp(p, 4.5, 4.9)
}

fn van_shift(p: f32) -> f32 {
    let k = ((p - 5.5) / 0.5).clamp(0.0, 1.0);
    k * k * 24.0
}

/// Where the parcel is at phase `p`.
fn parcel_pos(p: f32) -> Vec3 {
    let on_a = |x: f32| Vec3::new(x, BOX_Y, A_Z);
    let on_b = |x: f32| Vec3::new(x, BOX_Y, B_Z);
    let on_cart = |p: f32| Vec3::new(cart_x(p), CART_BED + BOX / 2.0, B_Z);
    let in_van = Vec3::new(VAN_REAR + 0.7, 1.25, B_Z);
    match p {
        p if p < 1.0 => on_a(PACK_X),
        p if p < 2.0 => on_a(PACK_X + (LABEL_X - PACK_X) * ramp(p, 1.0, 1.5)),
        p if p < 3.0 => on_a(LABEL_X + (SCAN_X - LABEL_X) * ramp(p, 2.0, 2.5) + (A_END - SCAN_X) * ramp(p, 2.5, 3.0)),
        p if p < 4.0 => arc(on_a(A_END), on_b(B_START), ramp(p, 3.25, 3.75), 0.9),
        p if p < 4.3 => on_b(B_START + (B_END - B_START) * ramp(p, 4.0, 4.3)),
        p if p < 4.5 => arc(on_b(B_END), on_cart(p), ramp(p, 4.3, 4.5), 0.7),
        p if p < 4.9 => on_cart(p),
        p if p < 5.0 => arc(on_cart(p), in_van, ramp(p, 4.9, 5.0), 0.5),
        p => in_van + Vec3::X * van_shift(p),
    }
}

fn item_pos(p: f32) -> Vec3 {
    let riding = Vec3::new(A_START + (PACK_X - 0.9 - A_START) * ramp(p, 0.0, 0.5), BELT_Y + 0.2, A_Z);
    if p < 0.5 { riding } else { arc(Vec3::new(PACK_X - 0.9, BELT_Y + 0.2, A_Z), Vec3::new(PACK_X, BOX_Y, A_Z), ramp(p, 0.5, 0.8), 0.9) }
}

/// The phase the run asks for: a running stage holds in the middle of its step.
fn target_phase(states: &[StageState; 6]) -> f32 {
    let mut target = 0.0;
    for (i, s) in states.iter().enumerate() {
        match s {
            StageState::Done | StageState::Skipped => target = i as f32 + 1.0,
            StageState::Running | StageState::Failed => return i as f32 + 0.5,
            StageState::Waiting => break,
        }
    }
    target
}

// ---- building the scene

fn spawn_worker(commands: &mut Commands, meshes: &mut Assets<Mesh>, skin: &Handle<StandardMaterial>, suit: &Handle<StandardMaterial>, vest: &Handle<StandardMaterial>, dark: &Handle<StandardMaterial>, at: Vec3) -> Worker {
    let mut arms = [Entity::PLACEHOLDER; 2];
    let mut legs = [Entity::PLACEHOLDER; 2];
    let root = commands
        .spawn((Transform::from_translation(at), Visibility::default()))
        .with_children(|p| {
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.56, 0.7, 0.32))), MeshMaterial3d(vest.clone()), Transform::from_xyz(0.0, 1.12, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.34, 0.34, 0.34))), MeshMaterial3d(skin.clone()), Transform::from_xyz(0.0, 1.66, 0.0)));
            // A cap with a peak, so the facing direction reads at a glance.
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.38, 0.12, 0.38))), MeshMaterial3d(suit.clone()), Transform::from_xyz(0.0, 1.88, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.34, 0.05, 0.2))), MeshMaterial3d(suit.clone()), Transform::from_xyz(0.0, 1.84, 0.26)));
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                arms[k] = p
                    .spawn((Transform::from_xyz(side * 0.37, 1.42, 0.0), Visibility::default()))
                    .with_children(|a| {
                        a.spawn((Mesh3d(meshes.add(Cuboid::new(0.15, 0.6, 0.16))), MeshMaterial3d(suit.clone()), Transform::from_xyz(0.0, -0.26, 0.0)));
                        a.spawn((Mesh3d(meshes.add(Cuboid::new(0.15, 0.14, 0.16))), MeshMaterial3d(skin.clone()), Transform::from_xyz(0.0, -0.62, 0.0)));
                    })
                    .id();
                legs[k] = p
                    .spawn((Transform::from_xyz(side * 0.15, 0.76, 0.0), Visibility::default()))
                    .with_children(|l| {
                        l.spawn((Mesh3d(meshes.add(Cuboid::new(0.22, 0.76, 0.24))), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, -0.38, 0.0)));
                    })
                    .id();
            }
        })
        .id();
    Worker { root, arms, legs }
}

fn spawn_belt(commands: &mut Commands, meshes: &mut Assets<Mesh>, frame: &Handle<StandardMaterial>, slat: &Handle<StandardMaterial>, stripe: &Handle<StandardMaterial>, from: f32, to: f32, z: f32) -> Vec<Entity> {
    let len = to - from;
    let mid = (from + to) / 2.0;
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(len, 0.26, 1.1))), MeshMaterial3d(frame.clone()), Transform::from_xyz(mid, BELT_Y - 0.19, z)));
    let mut x = from + 0.5;
    while x < to {
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.14, BELT_Y - 0.3, 0.9))), MeshMaterial3d(frame.clone()), Transform::from_xyz(x, (BELT_Y - 0.3) / 2.0, z)));
        x += 2.4;
    }
    // Yellow safety lines on the floor along the belt.
    for side in [-1.0, 1.0] {
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(len + 0.6, 0.02, 0.1))), MeshMaterial3d(stripe.clone()), Transform::from_xyz(mid, 0.01, z + side * 0.95)));
    }
    let slat_mesh = meshes.add(Cuboid::new(0.34, 0.06, 0.96));
    (0..(len / 0.6) as usize).map(|_| commands.spawn((Mesh3d(slat_mesh.clone()), MeshMaterial3d(slat.clone()), Transform::from_xyz(from, BELT_Y - 0.03, z))).id()).collect()
}

pub fn setup(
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

    let night = Color::srgb_u8(14, 14, 32);
    let camera = commands
        .spawn((
            WarehouseCam,
            Camera3d::default(),
            Camera { order: -1, is_active: false, clear_color: ClearColorConfig::Custom(night), ..default() },
            RenderTarget::Image(target.into()),
            Msaa::Off,
            DistanceFog { color: night, falloff: FogFalloff::Linear { start: 20.0, end: 52.0 }, ..default() },
            Transform::from_xyz(-9.0, 6.0, 10.0).looking_at(Vec3::new(PACK_X, 1.0, A_Z), Vec3::Y),
        ))
        .id();
    commands.spawn((DirectionalLight { illuminance: 9500.0, ..default() }, Transform::from_xyz(5.0, 12.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((DirectionalLight { illuminance: 2600.0, color: Color::srgb(0.6, 0.7, 1.0), ..default() }, Transform::from_xyz(-8.0, 5.0, -6.0).looking_at(Vec3::ZERO, Vec3::Y)));

    let m = &mut *materials;
    let steel = flat(m, Color::srgb(0.24, 0.27, 0.40), 0.0);
    let dark = flat(m, Color::srgb(0.10, 0.11, 0.20), 0.0);
    let rubber = flat(m, Color::srgb(0.16, 0.17, 0.27), 0.0);
    let yellow = flat(m, Color::srgb(1.0, 0.80, 0.22), 0.25);
    let cardboard = flat(m, Color::srgb(0.80, 0.58, 0.36), 0.05);
    let cardboard_dark = flat(m, Color::srgb(0.62, 0.43, 0.26), 0.0);
    let tape = flat(m, Color::srgb(0.93, 0.86, 0.70), 0.1);
    let white = flat(m, Color::srgb(0.95, 0.94, 0.90), 0.15);
    let teal = flat(m, Color::srgb(0.16, 0.74, 0.78), 0.2);
    let orange = flat(m, Color::srgb(1.0, 0.52, 0.18), 0.3);
    let skin = flat(m, Color::srgb(0.96, 0.76, 0.60), 0.1);
    let suit = flat(m, Color::srgb(0.27, 0.36, 0.75), 0.05);
    let glass = flat(m, Color::srgb(0.45, 0.80, 0.95), 0.5);
    let wall = flat(m, Color::srgb(0.13, 0.14, 0.26), 0.0);

    // Floor and back wall.
    let tiles = images.add(floor_texture());
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(140.0, 140.0))),
        MeshMaterial3d(materials.add(StandardMaterial { base_color_texture: Some(tiles), uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(70.0)), perceptual_roughness: 1.0, reflectance: 0.0, ..default() })),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(60.0, 9.0, 0.4))), MeshMaterial3d(wall.clone()), Transform::from_xyz(2.0, 4.5, -7.2)));

    // Storage racks with parcels along the back wall.
    let parcel_mats = [cardboard.clone(), cardboard_dark.clone(), tape.clone()];
    for rack in 0..5 {
        let x0 = -15.0 + rack as f32 * 7.0;
        for post in 0..3 {
            commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.14, 5.0, 0.14))), MeshMaterial3d(orange.clone()), Transform::from_xyz(x0 + post as f32 * 2.9, 2.5, -5.6)));
        }
        for level in 0..3 {
            let y = 0.9 + level as f32 * 1.6;
            commands.spawn((Mesh3d(meshes.add(Cuboid::new(5.9, 0.1, 1.3))), MeshMaterial3d(steel.clone()), Transform::from_xyz(x0 + 2.9, y, -5.9)));
            for slot in 0..6 {
                let h = hash(rack * 31 + level * 7 + slot, 5);
                if h % 5 == 0 {
                    continue;
                }
                let s = 0.55 + (h >> 4 & 3) as f32 * 0.12;
                commands.spawn((
                    Mesh3d(meshes.add(Cuboid::new(s, s * 0.85, s))),
                    MeshMaterial3d(parcel_mats[(h >> 8) as usize % 3].clone()),
                    Transform::from_xyz(x0 + 0.5 + slot as f32 * 0.95, y + 0.05 + s * 0.425, -5.9),
                ));
            }
        }
    }

    let slats_a = spawn_belt(&mut commands, &mut meshes, &steel, &rubber, &yellow, A_START, A_END + 0.5, A_Z);
    let slats_b = spawn_belt(&mut commands, &mut meshes, &steel, &rubber, &yellow, B_START - 0.5, B_END + 0.5, B_Z);

    // Status lamps: one post per stage.
    let lamps: [Handle<StandardMaterial>; 6] = std::array::from_fn(|_| flat(&mut materials, Color::srgb(0.25, 0.26, 0.4), 0.0));
    for (i, at) in LAMPS.iter().enumerate() {
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.1, at.y, 0.1))), MeshMaterial3d(dark.clone()), Transform::from_xyz(at.x, at.y / 2.0, at.z)));
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.34, 0.34, 0.34))), MeshMaterial3d(lamps[i].clone()), Transform::from_translation(*at)));
    }

    // Stage 0: the packing table and the item.
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(1.6, 0.08, 0.7))), MeshMaterial3d(steel.clone()), Transform::from_xyz(PACK_X, BELT_Y + 0.02, A_Z - 0.95)));
    let item = commands
        .spawn((Mesh3d(meshes.add(Cuboid::new(0.34, 0.34, 0.34))), MeshMaterial3d(flat(&mut materials, Color::srgb(1.0, 0.84, 0.3), 2.2)), Transform::from_translation(item_pos(0.0))))
        .with_children(|p| {
            p.spawn(PointLight { intensity: 90_000.0, range: 6.0, color: Color::srgb(1.0, 0.85, 0.4), ..default() });
        })
        .id();

    // The parcel: a box with two flaps and a label.
    let mut flaps = [Entity::PLACEHOLDER; 2];
    let mut label = Entity::PLACEHOLDER;
    let parcel = commands
        .spawn((Mesh3d(meshes.add(Cuboid::new(BOX, BOX, BOX))), MeshMaterial3d(cardboard.clone()), Transform::from_translation(parcel_pos(0.0))))
        .with_children(|p| {
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                flaps[k] = p
                    .spawn((Transform::from_xyz(side * BOX / 2.0, BOX / 2.0, 0.0), Visibility::default()))
                    .with_children(|f| {
                        f.spawn((Mesh3d(meshes.add(Cuboid::new(BOX / 2.0, 0.04, BOX))), MeshMaterial3d(cardboard_dark.clone()), Transform::from_xyz(-side * BOX / 4.0, 0.02, 0.0)));
                    })
                    .id();
            }
            // Tape over the seam, part of the lid look once the flaps are down.
            label = p
                .spawn((Transform::from_xyz(0.0, 0.02, BOX / 2.0 + 0.011).with_scale(Vec3::ZERO), Visibility::default()))
                .with_children(|l| {
                    l.spawn((Mesh3d(meshes.add(Cuboid::new(0.42, 0.3, 0.02))), MeshMaterial3d(white.clone())));
                    l.spawn((Mesh3d(meshes.add(Cuboid::new(0.42, 0.07, 0.024))), MeshMaterial3d(teal.clone()), Transform::from_xyz(0.0, 0.1, 0.0)));
                    l.spawn((Mesh3d(meshes.add(Cuboid::new(0.26, 0.03, 0.024))), MeshMaterial3d(dark.clone()), Transform::from_xyz(-0.05, -0.02, 0.0)));
                    l.spawn((Mesh3d(meshes.add(Cuboid::new(0.18, 0.03, 0.024))), MeshMaterial3d(dark.clone()), Transform::from_xyz(-0.09, -0.08, 0.0)));
                })
                .id();
        })
        .id();

    // Stage 1: the labeler, a press on a post.
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.2, 2.6, 0.2))), MeshMaterial3d(steel.clone()), Transform::from_xyz(LABEL_X, 1.3, A_Z - 0.85)));
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 1.1))), MeshMaterial3d(steel.clone()), Transform::from_xyz(LABEL_X, 2.6, A_Z - 0.4)));
    let stamp = commands
        .spawn((Transform::from_xyz(LABEL_X, 2.3, A_Z), Visibility::default()))
        .with_children(|p| {
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.12, 0.5, 0.12))), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, 0.2, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.5, 0.14, 0.4))), MeshMaterial3d(teal.clone()), Transform::from_xyz(0.0, -0.1, 0.0)));
        })
        .id();

    // Stage 2: the scanner gate.
    let scan_light = flat(&mut materials, Color::srgb(0.2, 0.9, 0.6), 0.2);
    for side in [-1.0, 1.0] {
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.9, 2.5, 0.16))), MeshMaterial3d(steel.clone()), Transform::from_xyz(SCAN_X, 1.25, A_Z + side * 0.72)));
    }
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.9, 0.2, 1.6))), MeshMaterial3d(steel.clone()), Transform::from_xyz(SCAN_X, 2.55, A_Z)));
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.7, 0.06, 1.2))), MeshMaterial3d(scan_light.clone()), Transform::from_xyz(SCAN_X, 2.42, A_Z)));

    // Stage 3 and 4: two workers and the cart.
    let mover = spawn_worker(&mut commands, &mut meshes, &skin, &suit, &orange, &dark, Vec3::new(0.0, 0.0, 0.0));
    let loader = spawn_worker(&mut commands, &mut meshes, &skin, &suit, &yellow, &dark, Vec3::new(CART_START - 0.95, 0.0, B_Z));
    let wheel = meshes.add(Cylinder::new(0.14, 0.1).mesh().resolution(8));
    let cart = commands
        .spawn((Transform::from_xyz(CART_START, 0.0, B_Z), Visibility::default()))
        .with_children(|p| {
            p.spawn((Mesh3d(meshes.add(Cuboid::new(1.15, 0.1, 0.85))), MeshMaterial3d(steel.clone()), Transform::from_xyz(0.0, CART_BED - 0.05, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.07, 0.95, 0.07))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(-0.56, CART_BED + 0.45, -0.36)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.07, 0.95, 0.07))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(-0.56, CART_BED + 0.45, 0.36)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.07, 0.07, 0.8))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(-0.56, CART_BED + 0.92, 0.0)));
            for (x, z) in [(-0.42, -0.36), (-0.42, 0.36), (0.42, -0.36), (0.42, 0.36)] {
                p.spawn((Mesh3d(wheel.clone()), MeshMaterial3d(dark.clone()), Transform::from_xyz(x, 0.14, z).with_rotation(Quat::from_rotation_x(PI / 2.0))));
            }
        })
        .id();

    // Stage 5: the van. No logo: it is nobody's van.
    let mut doors = [Entity::PLACEHOLDER; 2];
    let big_wheel = meshes.add(Cylinder::new(0.42, 0.26).mesh().resolution(10));
    let van = commands
        .spawn((Transform::from_xyz(VAN_X, 0.0, B_Z), Visibility::default()))
        .with_children(|p| {
            // Cargo box: floor, roof, front wall and two sides, so the open rear shows the inside.
            p.spawn((Mesh3d(meshes.add(Cuboid::new(3.4, 0.14, 2.0))), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, 0.82, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(3.4, 0.12, 2.0))), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, 2.72, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.12, 1.9, 2.0))), MeshMaterial3d(white.clone()), Transform::from_xyz(1.64, 1.77, 0.0)));
            for side in [-1.0, 1.0] {
                p.spawn((Mesh3d(meshes.add(Cuboid::new(3.4, 1.9, 0.1))), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, 1.77, side * 0.95)));
                p.spawn((Mesh3d(meshes.add(Cuboid::new(3.4, 0.22, 0.12))), MeshMaterial3d(teal.clone()), Transform::from_xyz(0.0, 1.5, side * 0.96)));
            }
            // Cab.
            p.spawn((Mesh3d(meshes.add(Cuboid::new(1.3, 1.5, 1.9))), MeshMaterial3d(teal.clone()), Transform::from_xyz(2.35, 1.5, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.08, 0.6, 1.6))), MeshMaterial3d(glass.clone()), Transform::from_xyz(3.0, 1.85, 0.0)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.6, 0.5, 0.06))), MeshMaterial3d(glass.clone()), Transform::from_xyz(2.5, 1.85, 0.96)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.16, 0.18, 0.4))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(3.0, 1.0, 0.6)));
            p.spawn((Mesh3d(meshes.add(Cuboid::new(0.16, 0.18, 0.4))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(3.0, 1.0, -0.6)));
            for (x, z) in [(-1.0, -0.92), (-1.0, 0.92), (2.2, -0.92), (2.2, 0.92)] {
                p.spawn((Mesh3d(big_wheel.clone()), MeshMaterial3d(dark.clone()), Transform::from_xyz(x, 0.42, z).with_rotation(Quat::from_rotation_x(PI / 2.0))));
            }
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                doors[k] = p
                    .spawn((Transform::from_xyz(-1.72, 1.77, side * 0.98), Visibility::default()))
                    .with_children(|d| {
                        d.spawn((Mesh3d(meshes.add(Cuboid::new(0.08, 1.86, 0.97))), MeshMaterial3d(white.clone()), Transform::from_xyz(0.0, 0.0, -side * 0.485)));
                        d.spawn((Mesh3d(meshes.add(Cuboid::new(0.1, 0.22, 0.97))), MeshMaterial3d(teal.clone()), Transform::from_xyz(0.0, -0.27, -side * 0.485)));
                    })
                    .id();
            }
        })
        .id();
    // The loading dock line where the van waits.
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.14, 0.02, 3.4))), MeshMaterial3d(yellow.clone()), Transform::from_xyz(VAN_REAR - 0.5, 0.01, B_Z)));

    // A pool of particles: sparks, dust and fireworks.
    let bit = meshes.add(Cuboid::new(0.13, 0.13, 0.13));
    let bit_mats: Vec<_> = [(1.0, 0.84, 0.3), (0.25, 0.88, 0.59), (1.0, 0.36, 0.66), (0.16, 0.82, 0.86), (0.9, 0.9, 0.95)].into_iter().map(|(r, g, b)| flat(&mut materials, Color::srgb(r, g, b), 2.6)).collect();
    for i in 0..220 {
        commands.spawn((Dust { vel: Vec3::ZERO, life: 0.0, max: 1.0 }, Mesh3d(bit.clone()), MeshMaterial3d(bit_mats[i % bit_mats.len()].clone()), Transform::from_scale(Vec3::ZERO)));
    }

    commands.insert_resource(Warehouse {
        camera,
        item,
        parcel,
        flaps,
        label,
        stamp,
        scan_light,
        mover,
        loader,
        cart,
        van,
        doors,
        slats_a,
        slats_b,
        lamps,
        last: [StageState::Waiting; 6],
        phase: 0.0,
        look: Vec3::new(PACK_X, 1.0, A_Z),
        angle: 0.0,
        shake: 0.0,
        fireworks: 0.0,
    });
}

fn burst(dust: &mut Query<(&mut Dust, &mut Transform), Without<WarehouseCam>>, at: Vec3, count: usize, power: f32, seed: u32) {
    let mut left = count;
    for (n, (mut bit, mut tf)) in dust.iter_mut().enumerate() {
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
        bit.max = 0.6 + (h >> 5 & 63) as f32 / 80.0;
        bit.life = bit.max;
        tf.translation = at;
        left -= 1;
    }
}

fn pose_worker(parts: &mut Query<&mut Transform, (Without<WarehouseCam>, Without<Dust>)>, w: &Worker, at: Vec3, yaw: f32, arms: f32, stride: f32) {
    if let Ok(mut tf) = parts.get_mut(w.root) {
        tf.translation = at;
        tf.rotation = Quat::from_rotation_y(yaw);
    }
    for (k, arm) in w.arms.iter().enumerate() {
        if let Ok(mut tf) = parts.get_mut(*arm) {
            // Raised arms reach forward; a free arm swings against the leg on its side.
            let swing = if arms > 0.05 { 0.0 } else { stride * if k == 0 { 1.0 } else { -1.0 } };
            tf.rotation = Quat::from_rotation_x(-arms + swing);
        }
    }
    for (k, leg) in w.legs.iter().enumerate() {
        if let Ok(mut tf) = parts.get_mut(*leg) {
            tf.rotation = Quat::from_rotation_x(stride * if k == 0 { -1.0 } else { 1.0 });
        }
    }
}

fn yaw_to(from: Vec3, to: Vec3) -> f32 {
    (to.x - from.x).atan2(to.z - from.z)
}

#[allow(clippy::too_many_arguments)]
pub fn animate(
    time: Res<Time>,
    mut state: ResMut<AppState>,
    mut wh: ResMut<Warehouse>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &GlobalTransform), With<WarehouseCam>>,
    mut parts: Query<&mut Transform, (Without<WarehouseCam>, Without<Dust>)>,
    mut dust: Query<(&mut Dust, &mut Transform), Without<WarehouseCam>>,
) {
    let state = &mut *state;
    let wh = &mut *wh;
    let Ok((mut camera, mut cam_tf, cam_gt)) = cameras.get_mut(wh.camera) else { return };
    let Some(run) = state.deploy.as_ref().filter(|r| r.open) else {
        camera.is_active = false;
        return;
    };
    if !camera.is_active {
        // A new showing: everything goes back to the start.
        camera.is_active = true;
        wh.last = [StageState::Waiting; 6];
        wh.phase = 0.0;
        wh.look = Vec3::new(PACK_X - 1.5, 1.0, A_Z);
        wh.fireworks = 0.0;
        wh.shake = 0.0;
    }
    let motion = state.store.settings.animations;
    let dt = if motion { time.delta_secs().min(0.05) } else { 0.0 };
    let t = if motion { time.elapsed_secs() } else { 0.0 };
    let now = state.now;

    // Sounds and sparks when a stage changes.
    for i in 0..6 {
        let (was, is) = (wh.last[i], run.states[i]);
        if was == is {
            continue;
        }
        wh.last[i] = is;
        match is {
            StageState::Done => {
                if motion {
                    burst(&mut dust, LAMPS[i], 18, 2.6, (t * 1000.0) as u32 + i as u32);
                }
                state.sfx.push(if i == 5 { Sfx::Fanfare } else { Sfx::Coin });
            }
            StageState::Failed => {
                if motion {
                    burst(&mut dust, parcel_pos(wh.phase) + Vec3::Y * 0.5, 36, 4.0, (t * 1000.0) as u32);
                    wh.shake = 1.0;
                }
                state.sfx.push(Sfx::Error);
            }
            StageState::Running => state.sfx.push(Sfx::Whoosh),
            _ => {}
        }
    }

    // The phase follows the run. It hurries when it is far behind, for example after a skipped stage.
    let target = target_phase(&run.states);
    let before = wh.phase;
    if !motion || target < wh.phase {
        wh.phase = target;
    } else {
        let gap = target - wh.phase;
        let speed = if gap > 1.2 { 2.4 } else { 0.85 };
        wh.phase = (wh.phase + dt * speed).min(target);
    }
    let p = wh.phase;
    let moving = (p - before).abs() > 1e-5;
    let failed = run.failed();

    // Lamps.
    let pulse = (t * 6.0).sin() * 0.5 + 0.5;
    for i in 0..6 {
        let (c, glow) = match run.states[i] {
            StageState::Waiting => (Color::srgb(0.25, 0.26, 0.40), 0.0),
            StageState::Running => (Color::srgb(1.0, 0.80, 0.25), 0.8 + 2.0 * pulse),
            StageState::Done => (Color::srgb(0.25, 0.88, 0.55), 2.0),
            StageState::Failed => (Color::srgb(1.0, 0.28, 0.32), 1.2 + 2.2 * pulse),
            StageState::Skipped => (Color::srgb(0.38, 0.42, 0.55), 0.15),
        };
        if let Some(mut m) = materials.get_mut(&wh.lamps[i]) {
            let l = c.to_linear();
            m.base_color = c;
            m.emissive = LinearRgba::rgb(l.red * glow, l.green * glow, l.blue * glow);
        }
    }
    // The scanner glows while the parcel is inside the gate.
    if let Some(mut m) = materials.get_mut(&wh.scan_light) {
        let inside = (2.35..2.75).contains(&p);
        let bad = run.states[2] == StageState::Failed;
        let g = if inside { 1.5 + 2.5 * (t * 10.0).sin().abs() } else { 0.2 };
        m.emissive = if bad { LinearRgba::rgb(3.0 * pulse + 0.6, 0.1, 0.1) } else { LinearRgba::rgb(0.1 * g, 0.9 * g, 0.55 * g) };
    }

    // Belts run while something rides them.
    let a_runs = motion && (p < 0.5 || (1.0..1.5).contains(&p) || (2.0..3.0).contains(&p)) && moving;
    let b_runs = motion && (4.0..4.3).contains(&p) && moving;
    for (slats, from, len, runs) in [(&wh.slats_a, A_START, A_END + 0.5 - A_START, a_runs), (&wh.slats_b, B_START - 0.5, B_END + 1.0 - B_START, b_runs)] {
        let scroll = if runs { t * 1.6 } else { 0.0 };
        for (k, e) in slats.iter().enumerate() {
            if let Ok(mut tf) = parts.get_mut(*e) {
                tf.translation.x = from + 0.2 + (k as f32 * 0.6 + scroll).rem_euclid(len - 0.4);
            }
        }
    }

    // The item and the parcel.
    let box_at = parcel_pos(p);
    if let Ok(mut tf) = parts.get_mut(wh.item) {
        tf.translation = item_pos(p);
        tf.rotation = Quat::from_euler(EulerRot::YXZ, t * 2.0, t * 1.1, 0.0);
        tf.scale = Vec3::splat(1.0 - ramp(p, 0.7, 0.82));
    }
    if let Ok(mut tf) = parts.get_mut(wh.parcel) {
        let wobble = if failed { Vec3::new((t * 43.0).sin(), 0.0, (t * 37.0).cos()) * 0.03 } else { Vec3::ZERO };
        tf.translation = box_at + wobble;
        // A failed parcel tips over.
        tf.rotation = Quat::from_rotation_z(if failed { 0.35 } else { 0.0 });
        tf.scale = Vec3::ONE;
    }
    let closed = ramp(p, 0.8, 1.0);
    for (k, flap) in wh.flaps.iter().enumerate() {
        if let Ok(mut tf) = parts.get_mut(*flap) {
            let side = if k == 0 { -1.0 } else { 1.0 };
            tf.rotation = Quat::from_rotation_z(side * -2.1 * (1.0 - closed));
        }
    }
    let press = (ramp(p, 1.5, 1.8) * PI).sin();
    if let Ok(mut tf) = parts.get_mut(wh.stamp) {
        tf.translation.y = 2.3 - press * 0.58;
    }
    if let Ok(mut tf) = parts.get_mut(wh.label) {
        let k = ramp(p, 1.63, 1.72);
        tf.scale = Vec3::splat(k * (1.0 + (1.0 - k) * 0.6));
    }

    // The mover carries the box from the first belt to the second.
    let mover_at = Vec3::ZERO;
    let (mover_yaw, mover_arms) = if (3.0..4.0).contains(&p) {
        let reach = ramp(p, 3.05, 3.25) * (1.0 - ramp(p, 3.75, 3.95));
        (yaw_to(mover_at, box_at), reach * 1.35)
    } else {
        // Waiting: looks down the belt the next parcel comes from.
        (yaw_to(mover_at, Vec3::new(A_END, 0.0, A_Z)) + (t * 0.7).sin() * 0.12, 0.0)
    };
    pose_worker(&mut parts, &wh.mover, mover_at + Vec3::Y * (t * 2.0).sin().abs() * 0.015, mover_yaw, mover_arms, 0.0);

    // The loader puts the box on the cart and rolls the cart to the van.
    let cx = cart_x(p);
    if let Ok(mut tf) = parts.get_mut(wh.cart) {
        tf.translation.x = cx;
    }
    let loader_at = Vec3::new(cx - 0.98, 0.0, B_Z);
    let rolling = (4.5..4.9).contains(&p) && moving;
    let lifting = ramp(p, 4.25, 4.32) * (1.0 - ramp(p, 4.47, 4.52)) + ramp(p, 4.88, 4.92) * (1.0 - ramp(p, 4.98, 5.0));
    let loader_yaw = if (4.25..4.5).contains(&p) { yaw_to(loader_at, box_at) } else { PI / 2.0 };
    let pushing = if (4.5..4.9).contains(&p) { 1.0 } else { 0.55 };
    let stride = if rolling { (cx * 5.0).sin() * 0.6 } else { 0.0 };
    pose_worker(&mut parts, &wh.loader, loader_at, loader_yaw, (lifting * 1.3).max(pushing), stride);

    // The van: doors close, the engine shakes, it drives away.
    let shift = van_shift(p);
    let idling = (5.3..5.5).contains(&p) || (p >= 5.5 && shift < 0.4);
    if let Ok(mut tf) = parts.get_mut(wh.van) {
        tf.translation = Vec3::new(VAN_X + shift, if idling && motion { (t * 38.0).sin() * 0.012 } else { 0.0 }, B_Z);
    }
    let open = 1.0 - ramp(p, 5.02, 5.3);
    for (k, door) in wh.doors.iter().enumerate() {
        if let Ok(mut tf) = parts.get_mut(*door) {
            let side = if k == 0 { -1.0 } else { 1.0 };
            tf.rotation = Quat::from_rotation_y(side * -1.9 * open);
        }
    }
    if motion && p > 5.3 && shift < 22.0 && !failed && (moving || idling) && hash((t * 30.0) as i32, 7) % 3 == 0 {
        // Exhaust and dust behind the wheels.
        burst(&mut dust, Vec3::new(VAN_REAR + shift - 0.1, 0.3, B_Z + 0.7), 1, 0.7, (t * 5000.0) as u32);
    }
    if motion && run.success() && p >= 5.99 {
        wh.fireworks -= dt;
        if wh.fireworks <= 0.0 && now - run.finished.unwrap_or(now) < 7.0 {
            wh.fireworks = 0.32;
            let h = hash((t * 100.0) as i32, 1);
            burst(&mut dust, Vec3::new(2.0 + (h % 13) as f32, 4.0 + (h >> 4 & 3) as f32, (h >> 8 & 7) as f32 - 3.0), 28, 4.0, h);
        }
    }

    for (mut bit, mut tf) in &mut dust {
        if bit.life <= 0.0 {
            continue;
        }
        if !motion {
            bit.life = 0.0;
            tf.scale = Vec3::ZERO;
            continue;
        }
        bit.life -= dt;
        bit.vel.y -= 7.0 * dt;
        let v = bit.vel;
        tf.translation += v * dt;
        if tf.translation.y < 0.07 {
            tf.translation.y = 0.07;
            bit.vel.y = -bit.vel.y * 0.4;
        }
        tf.scale = Vec3::splat((bit.life / bit.max).clamp(0.0, 1.0));
        tf.rotate_y(dt * 5.0);
    }

    // The camera stays with the parcel. At the end it pulls back to show the whole floor.
    wh.shake = (wh.shake - dt * 2.5).max(0.0);
    let done = run.success() && p >= 5.99;
    wh.angle += dt * 0.18;
    let subject = if p < 0.8 { item_pos(p).lerp(box_at, ramp(p, 0.3, 0.8)) } else { box_at };
    let (focus, dist, height) = if done {
        (Vec3::new(2.0, 1.0, 0.0), 18.0, 8.0)
    } else if p > 5.5 {
        // Let the van leave the frame instead of chasing it.
        (Vec3::new(VAN_X + shift.min(5.0), 1.2, B_Z), 13.0, 5.5)
    } else {
        (Vec3::new(subject.x, 1.1, subject.z * 0.6), 9.5, 4.6)
    };
    wh.look = if motion { wh.look.lerp(focus, 1.0 - (-dt * 2.2).exp()) } else { focus };
    // From the cart on, the camera moves behind the van so the open doors and the load are in view.
    let a = 0.42 * (1.0 - 2.4 * ramp(p, 4.3, 4.9)) + wh.angle.sin() * 0.2;
    let jitter = Vec3::new((t * 61.0).sin(), (t * 47.0).cos(), 0.0) * wh.shake * 0.3;
    let eye = wh.look + Vec3::new(a.sin() * dist, height, a.cos() * dist) + jitter;
    cam_tf.translation = if motion { cam_tf.translation.lerp(eye, 1.0 - (-dt * 2.6).exp()) } else { eye };
    *cam_tf = cam_tf.looking_at(wh.look + Vec3::Y * 0.5, Vec3::Y);

    // Lamp positions on the picture, for the stage names the UI draws over it.
    for i in 0..6 {
        state.deploy_labels[i] = camera
            .world_to_viewport(cam_gt, LAMPS[i] + Vec3::Y * 0.5)
            .ok()
            .map(|v| (v.x / VIEW_W as f32, v.y / VIEW_H as f32))
            .filter(|_| (cam_gt.translation() - LAMPS[i]).dot(*cam_gt.forward()) < 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StageState::*;

    #[test]
    fn the_phase_follows_the_stages() {
        assert_eq!(target_phase(&[Waiting; 6]), 0.0);
        assert_eq!(target_phase(&[Running, Waiting, Waiting, Waiting, Waiting, Waiting]), 0.5);
        assert_eq!(target_phase(&[Done, Done, Running, Waiting, Waiting, Waiting]), 2.5);
        assert_eq!(target_phase(&[Done, Done, Failed, Waiting, Waiting, Waiting]), 2.5);
        assert_eq!(target_phase(&[Done, Skipped, Skipped, Skipped, Skipped, Skipped]), 6.0);
        assert_eq!(target_phase(&[Done; 6]), 6.0);
    }

    #[test]
    fn the_parcel_never_jumps() {
        // Small steps of the phase must give small steps of the parcel, at every hand-over.
        let mut last = parcel_pos(0.0);
        let mut p = 0.0;
        while p < 6.0 {
            p += 0.002;
            let at = parcel_pos(p);
            assert!((at - last).length() < 0.25, "jump of {} at phase {p}", (at - last).length());
            last = at;
        }
        assert!(parcel_pos(6.0).x > VAN_X + 20.0, "the van takes the parcel away");
        assert!((parcel_pos(3.0) - Vec3::new(A_END, BOX_Y, A_Z)).length() < 0.01);
        assert!((parcel_pos(4.0) - Vec3::new(B_START, BOX_Y, B_Z)).length() < 0.01);
    }
}

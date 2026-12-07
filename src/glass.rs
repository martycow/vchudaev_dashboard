//! The glass renderer. The UI registers every glass panel while it lays itself out; one
//! full-window shader then draws the colour field and all panels with blur, refraction and light.

use bevy::asset::{load_internal_asset, uuid_handle};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2d, Material2dPlugin};
use bevy_egui::egui;

pub const MAX_PANELS: usize = 64;
const SHADER: Handle<Shader> = uuid_handle!("6b0f6c1e-3a57-4d2b-9a46-51f0c2b7a901");

#[derive(Clone, Copy, ShaderType, Debug)]
pub struct PanelData {
    pub frame: Vec4,
    pub optics: Vec4,
    pub pointer: Vec4,
    pub accent: Vec4,
    pub palette: [Vec4; 4],
    pub rects: [Vec4; MAX_PANELS],
    pub shape: [Vec4; MAX_PANELS],
    pub tint: [Vec4; MAX_PANELS],
    pub clip: [Vec4; MAX_PANELS],
}

impl Default for PanelData {
    fn default() -> Self {
        PanelData {
            frame: Vec4::ZERO,
            optics: Vec4::new(18.0, 26.0, 1.0, 1.0),
            pointer: Vec4::new(-1000.0, -1000.0, 0.0, 1.0),
            accent: Vec4::new(1.0, 0.3, 0.6, 1.0),
            palette: [Vec4::ONE; 4],
            rects: [Vec4::ZERO; MAX_PANELS],
            shape: [Vec4::ZERO; MAX_PANELS],
            tint: [Vec4::ZERO; MAX_PANELS],
            clip: [Vec4::ZERO; MAX_PANELS],
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GlassMaterial {
    #[uniform(0)]
    pub data: PanelData,
}

impl Material2d for GlassMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// One glass panel for this frame.
#[derive(Clone, Copy)]
pub struct Pane {
    pub rect: egui::Rect,
    pub radius: f32,
    pub tint: [f32; 3],
    pub tint_strength: f32,
    pub opacity: f32,
    pub glow: f32,
    pub clip: egui::Rect,
    pub dim: bool,
}

/// What the UI asks the shader to draw this frame.
#[derive(Resource, Default)]
pub struct GlassLayer {
    pub panes: Vec<Pane>,
    pub accent: [f32; 3],
    pub palette: [[f32; 3]; 4],
    /// blur, refraction, rim light, dark
    pub optics: [f32; 4],
    pub energy: f32,
    /// How much of the glass is its own body, 0.0 (clear) to 1.0 (solid).
    pub density: f32,
    /// How solid the window is: 1.0 hides the desktop, lower lets it show through, blurred.
    pub window: f32,
    pub pointer: egui::Pos2,
    pub pressed: bool,
}

impl GlassLayer {
    pub fn begin(&mut self) {
        self.panes.clear();
    }

    pub fn push(&mut self, pane: Pane) {
        if self.panes.len() < MAX_PANELS && pane.rect.is_positive() {
            self.panes.push(pane);
        }
    }
}

#[derive(Component)]
struct Backdrop;

pub struct GlassPlugin;

impl Plugin for GlassPlugin {
    fn build(&self, app: &mut App) {
        load_internal_asset!(app, SHADER, "glass.wgsl", Shader::from_wgsl);
        app.add_plugins(Material2dPlugin::<GlassMaterial>::default())
            .init_resource::<GlassLayer>()
            .add_systems(Startup, setup)
            .add_systems(Update, behind_window_blur)
            .add_systems(PostUpdate, sync.after(bevy_egui::EguiPostUpdateSet::EndPass));
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<GlassMaterial>>) {
    commands.spawn(Camera2d);
    commands.spawn((
        Mesh2d(meshes.add(Rectangle::new(1.0, 1.0))),
        MeshMaterial2d(materials.add(GlassMaterial { data: PanelData::default() })),
        Transform::default(),
        Backdrop,
    ));
}

fn sync(
    layer: Res<GlassLayer>,
    time: Res<Time>,
    windows: Query<&Window>,
    mut backdrop: Query<(&mut Transform, &MeshMaterial2d<GlassMaterial>), With<Backdrop>>,
    mut materials: ResMut<Assets<GlassMaterial>>,
) {
    let (Ok(window), Ok((mut transform, handle))) = (windows.single(), backdrop.single_mut()) else { return };
    let (w, h) = (window.width(), window.height());
    transform.scale = Vec3::new(w, h, 1.0);
    let Some(mut material) = materials.get_mut(&handle.0) else { return };
    let d = &mut material.data;
    d.frame = Vec4::new(time.elapsed_secs(), layer.panes.len() as f32, w, h);
    d.optics = Vec4::from_array(layer.optics);
    d.pointer = Vec4::new(layer.pointer.x, layer.pointer.y, if layer.pressed { 1.0 } else { 0.0 }, layer.energy);
    d.accent = Vec3::from_array(layer.accent).extend(layer.density);
    for i in 0..4 {
        // The first colour carries the window opacity in its fourth number.
        d.palette[i] = Vec3::from_array(layer.palette[i]).extend(layer.window);
    }
    for (i, p) in layer.panes.iter().enumerate() {
        d.rects[i] = Vec4::new(p.rect.min.x, p.rect.min.y, p.rect.width(), p.rect.height());
        d.shape[i] = Vec4::new(p.radius, p.tint_strength, p.opacity, p.glow);
        d.tint[i] = Vec4::new(p.tint[0], p.tint[1], p.tint[2], if p.dim { 1.0 } else { 0.0 });
        d.clip[i] = Vec4::new(p.clip.min.x, p.clip.min.y, p.clip.max.x, p.clip.max.y);
    }
}

/// Asks the macOS window server to blur what is behind the window, once. Where the shader
/// leaves the window see-through, the desktop shows frosted, with no tint of its own: the
/// colour comes from our glass. Terminal apps blur their windows the same way.
#[cfg(target_os = "macos")]
fn behind_window_blur(_main_thread: bevy::ecs::system::NonSendMarker, windows: Query<&bevy::window::RawHandleWrapper, With<bevy::window::PrimaryWindow>>, mut done: Local<bool>) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSMainConnectionID() -> i32;
        fn CGSSetWindowBackgroundBlurRadius(connection: i32, window: i32, radius: i32) -> i32;
    }
    if *done {
        return;
    }
    let Ok(handle) = windows.single() else { return };
    let raw_window_handle::RawWindowHandle::AppKit(handle) = handle.get_window_handle() else { return };
    *done = true;
    let view = handle.ns_view.as_ptr() as *mut AnyObject;
    // SAFETY: this system runs on the main thread, and `view` is the window's live content view.
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return;
        }
        let number: isize = msg_send![window, windowNumber];
        CGSSetWindowBackgroundBlurRadius(CGSMainConnectionID(), number as i32, 36);
    }
}

#[cfg(not(target_os = "macos"))]
fn behind_window_blur() {}

//! Pictures of the weapons, taken from the gun models themselves.
//!
//! At startup each gun gets two tiny photo studios, each a copy of its model
//! and a camera that renders it into a texture:
//!
//! - [`WeaponIcons`]: flat white, side on, for the HUD.
//! - [`WeaponRenders`]: in color and lit, turned toward the camera with the
//!   barrel raised, for the cards (and anything else that wants a portrait).
//!
//! After a few seconds the studios are torn down and the textures remain.
//! Nobody has to draw anything, and a new weapon gets both for free.
//!
//! The portraits' light is baked into the copy's colors rather than cast by a
//! lamp, so they come out the same whatever the sky is doing, on every
//! machine.

use bevy::{
    camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::NotShadowCaster,
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::TextureFormat,
};
use rand::{SeedableRng, rngs::StdRng};

use super::{WeaponKind, models};
use crate::lowpoly;

/// Icon textures are this many times wider than they are tall.
pub const ICON_ASPECT: f32 = 3.2;
const ICON_HEIGHT: u32 = 160;
/// And portraits.
pub const RENDER_ASPECT: f32 = 1.65;
const RENDER_HEIGHT: u32 = 448;
/// Studios render on their own layers, so the game camera never sees them.
const FIRST_LAYER: usize = 8;
/// Frames to keep the studio cameras running. Shaders compile in the
/// background, so the first frames can come out empty.
const STUDIO_FRAMES: u32 = 240;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, open_studios)
        .add_systems(Update, close_studios);
}

/// One white-on-transparent side view per weapon, indexed by
/// `WeaponKind::index`. Tint it with `ImageNode::color`.
#[derive(Resource)]
pub struct WeaponIcons(pub [Handle<Image>; WeaponKind::COUNT]);

impl WeaponIcons {
    pub fn get(&self, kind: WeaponKind) -> Handle<Image> {
        self.0[kind.index()].clone()
    }
}

/// One portrait in color per weapon, on transparency, [`RENDER_ASPECT`]
/// wide.
#[derive(Resource)]
pub struct WeaponRenders(pub [Handle<Image>; WeaponKind::COUNT]);

impl WeaponRenders {
    pub fn get(&self, kind: WeaponKind) -> Handle<Image> {
        self.0[kind.index()].clone()
    }
}

#[derive(Component)]
struct Studio;

/// How a portrait's gun is turned: barrel up, muzzle a little toward the
/// camera, and leaned over to show its top.
fn pose() -> Quat {
    Quat::from_rotation_x(0.36) * Quat::from_rotation_y(0.42) * Quat::from_rotation_z(0.34)
}

/// The least a portrait shows across, so a pistol isn't blown up to the size
/// of a rifle.
fn least_width(kind: WeaponKind) -> f32 {
    match kind {
        WeaponKind::Grenade => 0.24,
        WeaponKind::Glock | WeaponKind::Knife => 0.4,
        _ => 0.5,
    }
}

/// Bake a studio's light into a mesh's colors: a key light from above the
/// camera's left shoulder, a fill from below, and a sheen where a face
/// turns to the key (dark metal would otherwise be a black shape).
fn lit(mut mesh: Mesh) -> Mesh {
    // The camera looks along +x; +y is up and -z is to its left.
    let key = Vec3::new(-0.55, 0.78, -0.3).normalize();
    let fill = Vec3::new(-0.5, -0.35, 0.8).normalize();
    let normals: Vec<Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.iter().map(|&n| Vec3::from(n)).collect(),
        _ => return mesh,
    };
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (color, n) in colors.iter_mut().zip(normals) {
            let (k, f) = (n.dot(key).max(0.0), n.dot(fill).max(0.0));
            let light = 0.55 + 1.5 * k + 0.35 * f;
            let sheen = 0.045 * k * k;
            for v in &mut color[..3] {
                *v = *v * light + sheen;
            }
        }
    }
    mesh
}

/// Set up a studio: `mesh` on `layer`, and a camera from its left that fits
/// it into a `size` texture.
fn shoot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    mesh: Mesh,
    material: Handle<StandardMaterial>,
    layer: usize,
    size: UVec2,
    least_width: f32,
) -> Handle<Image> {
    let image = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let aspect = size.x as f32 / size.y as f32;
    // The outline from the camera: z runs across, y is up.
    let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
    for p in lowpoly::positions(&mesh) {
        low = low.min(Vec2::new(p.z, p.y));
        high = high.max(Vec2::new(p.z, p.y));
    }
    let center = (low + high) / 2.0;
    let extent = high - low;
    let width = (extent.x * 1.1)
        .max(extent.y * 1.1 * aspect)
        .max(least_width);
    let layers = RenderLayers::layer(layer);
    commands.spawn((
        Studio,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material),
        layers.clone(),
        NotShadowCaster,
    ));
    commands.spawn((
        Studio,
        Camera3d::default(),
        Camera {
            order: -10 - layer as isize,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::from(image.clone()),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width,
                height: width / aspect,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(-5.0, center.y, center.x)
            .looking_at(Vec3::new(0.0, center.y, center.x), Vec3::Y),
        layers,
        Msaa::Sample4,
        Tonemapping::None,
        DebandDither::Disabled,
    ));
    image
}

fn open_studios(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // Both unlit: white all over, and the mesh's own (lit) colors.
    let unlit = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        ..default()
    });
    let mut rng = StdRng::seed_from_u64(5);
    let built = WeaponKind::ALL.map(|kind| models::build(models::model(kind), &mut rng).whole());

    let mut layer = FIRST_LAYER;
    let mut next_layer = || {
        layer += 1;
        layer - 1
    };
    // From the gun's left, so the barrel points left.
    let icons = WeaponKind::ALL.map(|kind| {
        // No baked colors: a clean white silhouette.
        let mut plain = built[kind.index()].clone();
        plain.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        shoot(
            &mut commands,
            &mut meshes,
            &mut images,
            plain,
            unlit.clone(),
            next_layer(),
            UVec2::new((ICON_HEIGHT as f32 * ICON_ASPECT) as u32, ICON_HEIGHT),
            0.6,
        )
    });
    let renders = WeaponKind::ALL.map(|kind| {
        let posed = built[kind.index()]
            .clone()
            .transformed_by(Transform::from_rotation(pose()));
        shoot(
            &mut commands,
            &mut meshes,
            &mut images,
            lit(posed),
            unlit.clone(),
            next_layer(),
            UVec2::new((RENDER_HEIGHT as f32 * RENDER_ASPECT) as u32, RENDER_HEIGHT),
            least_width(kind),
        )
    });
    commands.insert_resource(WeaponIcons(icons));
    commands.insert_resource(WeaponRenders(renders));
}

fn close_studios(
    mut commands: Commands,
    studios: Query<Entity, With<Studio>>,
    mut frames: Local<u32>,
) {
    *frames += 1;
    if *frames == STUDIO_FRAMES {
        for entity in &studios {
            commands.entity(entity).despawn();
        }
    }
}

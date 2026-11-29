//! Looking closely at weapon models:
//!
//! - `showgun <weapon>`: a weapon's portrait (`WeaponRenders`, the picture on
//!   its card) on the screen at full size. `showgun off` takes it down.
//! - `inspect <weapon> [view]`: a weapon's model filling the screen,
//!   photographed straight on from its `left`, `right`, `below`, `above`,
//!   `front` or `back` in an even light. `inspect off` takes it down.

use bevy::prelude::*;

use crate::{
    console::{ConsoleAppExt, ConsoleCommand, Print},
    weapon::{RENDER_ASPECT, WeaponKind, WeaponRenders, model_mesh},
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (showgun, inspect));
    app.console_command(
        "showgun",
        "<weapon|off>",
        "show a weapon's portrait full size, to check its model",
    )
    .console_command(
        "inspect",
        "<weapon|off> [left|right|below|above|front|back]",
        "a weapon design filling the screen, to look at closely",
    );
}

#[derive(Component)]
struct Shown;

fn showgun(
    mut cmds: MessageReader<ConsoleCommand>,
    renders: Option<Res<WeaponRenders>>,
    shown: Query<Entity, With<Shown>>,
    mut print: MessageWriter<Print>,
    mut commands: Commands,
) {
    for cmd in cmds.read().filter(|c| c.name == "showgun") {
        for entity in &shown {
            commands.entity(entity).despawn();
        }
        let name = cmd.arg(0).unwrap_or("off");
        if name == "off" {
            continue;
        }
        let kind = WeaponKind::ALL
            .into_iter()
            .find(|k| k.def().name.eq_ignore_ascii_case(name));
        let (Some(kind), Some(renders)) = (kind, &renders) else {
            print.write(Print::error(format!("no weapon called '{name}'")));
            continue;
        };
        // On the cards' dark ground, so it's judged as it will be seen.
        commands
            .spawn((
                Shown,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.13, 0.11, 0.18)),
                GlobalZIndex(50),
            ))
            .with_child((
                Node {
                    width: px(1060),
                    height: px(1060.0 / RENDER_ASPECT),
                    ..default()
                },
                ImageNode::new(renders.get(kind)),
            ));
    }
}

/// A studio photographing a design for `inspect`: its model, its camera,
/// and the picture on the screen.
#[derive(Component)]
struct Inspected;

/// The layer the studio draws on, apart from everything else.
const INSPECT_LAYER: usize = 30;

/// Light a model evenly from every side the camera might see it from, so a
/// black part is a shape rather than a hole: brighter facing up, then facing
/// sideways, then front and back.
fn studio_light(mut mesh: Mesh) -> Mesh {
    use bevy::mesh::VertexAttributeValues;
    let normals: Vec<Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.iter().map(|&n| Vec3::from(n)).collect(),
        _ => return mesh,
    };
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (color, n) in colors.iter_mut().zip(normals) {
            let light = 0.9
                + 1.1 * n.y.max(0.0)
                + 0.7 * n.x.abs()
                + 0.45 * n.z.abs()
                + 0.3 * (-n.y).max(0.0);
            for v in &mut color[..3] {
                *v = *v * light + 0.02;
            }
        }
    }
    mesh
}

fn inspect(
    mut cmds: MessageReader<ConsoleCommand>,
    shown: Query<Entity, With<Inspected>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut print: MessageWriter<Print>,
    mut commands: Commands,
) {
    use bevy::{
        camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
        core_pipeline::tonemapping::{DebandDither, Tonemapping},
        render::render_resource::TextureFormat,
    };
    for cmd in cmds.read().filter(|c| c.name == "inspect") {
        for entity in &shown {
            commands.entity(entity).despawn();
        }
        let name = cmd.arg(0).unwrap_or("off");
        if name == "off" {
            continue;
        }
        let view = cmd.arg(1).unwrap_or("left");
        // The camera looks along +x from the gun's left; turn the gun so
        // the side asked for faces it.
        let turn = match view {
            "left" => Quat::IDENTITY,
            "right" => Quat::from_rotation_y(std::f32::consts::PI),
            "below" => Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
            "above" => Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            "front" => Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            "back" => Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            _ => {
                print.write(Print::error(
                    "view: left, right, below, above, front or back",
                ));
                continue;
            }
        };
        let kind = WeaponKind::ALL
            .into_iter()
            .find(|k| k.def().name.eq_ignore_ascii_case(name));
        let Some(mesh) = kind.map(model_mesh) else {
            print.write(Print::error(format!("no weapon called '{name}'")));
            continue;
        };
        let mesh = studio_light(mesh.transformed_by(Transform::from_rotation(turn)));
        let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
        for p in crate::lowpoly::positions(&mesh) {
            low = low.min(Vec2::new(p.z, p.y));
            high = high.max(Vec2::new(p.z, p.y));
        }
        let (center, extent) = ((low + high) / 2.0, high - low);
        let (w, h) = (2400u32, 1350u32);
        let aspect = w as f32 / h as f32;
        let width = (extent.x * 1.08).max(extent.y * 1.08 * aspect);
        let image = images.add(Image::new_target_texture(
            w,
            h,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
        let layer = RenderLayers::layer(INSPECT_LAYER);
        commands.spawn((
            Inspected,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                ..default()
            })),
            layer.clone(),
        ));
        commands.spawn((
            Inspected,
            Camera3d::default(),
            Camera {
                order: -2,
                clear_color: ClearColorConfig::Custom(Color::srgb(0.6, 0.61, 0.64)),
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
            layer,
            Msaa::Sample4,
            Tonemapping::None,
            DebandDither::Disabled,
        ));
        commands.spawn((
            Inspected,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            ImageNode::new(image),
            GlobalZIndex(50),
        ));
    }
}

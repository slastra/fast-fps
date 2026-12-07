//! Looking closely at weapon models:
//!
//! - `showgun <weapon>`: a weapon's portrait (`WeaponRenders`, the picture on
//!   its card) on the screen at full size. `showgun off` takes it down.
//! - `inspect <weapon> [view]`: a weapon's model filling the screen,
//!   photographed straight on from its `left`, `right`, `below`, `above`,
//!   `front` or `back` in an even light. `inspect off` takes it down.
//! - `inspect <zombie> [view] [pose] [phase]`: the same for a kind of
//!   zombie (walker, runner, brute, crawler, bloater, leaper), posed:
//!   `stand`, `walk`, `reach`, `swing`, `crawl`, `crouch` or `air`, at
//!   `phase` (0 to 1) through its stride. Views add `three`, three-quarter
//!   from the front left, as concept sheets draw them.
//! - `inspect <male|female> [view] [pose] [phase] [field value ...]`: a body
//!   shaped by numbers (`avatar/physique.rs`), as a zombie would walk:
//!   `inspect female three walk 0 height 1.6 belly 0.5`.

use bevy::prelude::*;

use crate::{
    avatar::{
        anim::{self, AvatarAnim, Gait},
        mob::MobLooks,
        physique::{Frame, Paints, Physique},
        rig::{self, Eyes, Look},
    },
    console::{ConsoleAppExt, ConsoleCommand, Print},
    survival::protocol::{BLOATER, BRUTE, CRAWLER, LEAPER, RUNNER, WALKER},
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
        "<weapon|zombie|male|female|off> [left|right|below|above|front|back|three] [pose] [phase] [field value ...]",
        "a weapon or zombie filling the screen, to look at closely",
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
    looks: Res<MobLooks>,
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
        let Some(turn) = view_turn(view) else {
            print.write(Print::error(
                "view: left, right, below, above, front, back or three",
            ));
            continue;
        };
        let kind = WeaponKind::ALL
            .into_iter()
            .find(|k| k.def().name.eq_ignore_ascii_case(name));
        let pose = cmd.arg(2).unwrap_or("stand");
        let built = if let Some(kind) = kind {
            Ok(model_mesh(kind))
        } else if let Some(p) = Physique::named(name) {
            shaped(p, &cmd.args[cmd.args.len().min(4)..])
                .and_then(|p| body(p, pose, cmd.arg(3), 1.0))
        } else {
            zombie(&looks, name, pose, cmd.arg(3), 1.0)
        };
        let mesh = match built {
            Ok(mesh) => mesh,
            Err(e) => {
                print.write(Print::error(e));
                continue;
            }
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

/// The turn that shows a model's `view` to a camera looking along +x, with
/// +z to the right of the picture: unturned, a model facing -z is seen from
/// its left, facing the picture's left, as a concept sheet's side view is.
pub(super) fn view_turn(view: &str) -> Option<Quat> {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    Some(match view {
        "left" => Quat::IDENTITY,
        "right" => Quat::from_rotation_y(PI),
        "below" => Quat::from_rotation_z(-FRAC_PI_2),
        "above" => Quat::from_rotation_z(FRAC_PI_2),
        "front" => Quat::from_rotation_y(FRAC_PI_2),
        "back" => Quat::from_rotation_y(-FRAC_PI_2),
        "three" => Quat::from_rotation_y(FRAC_PI_4),
        _ => return None,
    })
}

/// A kind of zombie by name, and how fast it walks (as the server's kinds
/// do), to pose it walking.
pub(super) fn zombie_kind(name: &str) -> Option<(u8, f32)> {
    Some(match name {
        "walker" => (WALKER, 2.2),
        "runner" => (RUNNER, 4.5),
        "brute" => (BRUTE, 1.6),
        "crawler" => (CRAWLER, 3.4),
        "bloater" => (BLOATER, 1.4),
        "leaper" => (LEAPER, 2.6),
        _ => return None,
    })
}

/// A kind of zombie in a pose, as one mesh standing at the origin, favoring
/// `side` (1 or -1: which way it lists and lolls, random in the game).
pub(super) fn zombie(
    looks: &MobLooks,
    name: &str,
    pose: &str,
    phase: Option<&str>,
    side: f32,
) -> Result<Mesh, String> {
    let (kind, speed) =
        zombie_kind(name).ok_or_else(|| format!("no weapon or zombie called '{name}'"))?;
    let look = looks
        .get(kind)
        .ok_or_else(|| format!("no look for {name} (survival isn't loaded)"))?;
    let body = look.look_for(0);
    let a = posed_anim(kind, speed, look.gait, body.frame(), pose, phase, side)?;
    Ok(rig::posed(&body, u64::from(kind) << 8, &anim::compute(&a)))
}

/// `p` with `args`' fields set: `height 1.9 belly 0.5`.
pub(super) fn shaped(mut p: Physique, args: &[String]) -> Result<Physique, String> {
    for pair in args.chunks(2) {
        let value = pair.get(1).and_then(|v| v.parse().ok());
        match (p.field(&pair[0]), value) {
            (Some(field), Some(value)) => *field = value,
            _ => {
                return Err(format!(
                    "'{}': fields are {}, each with a number",
                    pair[0],
                    Physique::FIELDS
                ));
            }
        }
    }
    Ok(p)
}

/// A body of this physique in a pose, walking as a walker does.
pub(super) fn body(
    p: Physique,
    pose: &str,
    phase: Option<&str>,
    side: f32,
) -> Result<Mesh, String> {
    let look = Look {
        eyes: Eyes::Dots,
        physique: Some(p),
        ..Look::new(
            Paints::ZOMBIE.top,
            Paints::ZOMBIE.bottom,
            Color::srgb(1.0, 0.25, 0.2),
        )
    };
    let gait = Gait {
        unarmed: true,
        ..Gait::default()
    };
    let a = posed_anim(WALKER, 2.2, gait, look.frame(), pose, phase, side)?;
    Ok(rig::posed(&look, 1, &anim::compute(&a)))
}

/// The animation state that puts a body of `kind`, walking at `speed`, in
/// `pose`.
fn posed_anim(
    kind: u8,
    speed: f32,
    gait: Gait,
    frame: Frame,
    pose: &str,
    phase: Option<&str>,
    side: f32,
) -> Result<AvatarAnim, String> {
    let mut a = AvatarAnim::default();
    a.gait = gait;
    a.frame = frame;
    a.side = side;
    a.phase = phase.and_then(|p| p.parse().ok()).unwrap_or(0.0);
    let walking = |a: &mut AvatarAnim| a.vel = Vec3::new(0.0, 0.0, -speed);
    match pose {
        "stand" => {}
        "walk" => {
            walking(&mut a);
            a.reach = if kind == CRAWLER { 0.0 } else { 1.0 };
            a.crawl = if kind == CRAWLER { 1.0 } else { 0.0 };
        }
        "reach" => a.reach = 1.0,
        "swing" => {
            a.reach = 1.0;
            a.swing = 1.0;
            // The phase runs through the server's 0.7 s swing.
            a.swing_age = a.phase * 0.7;
        }
        "crawl" => {
            walking(&mut a);
            a.crawl = 1.0;
        }
        "crouch" => a.crouch = 1.0,
        "air" => {
            a.air = 1.0;
            a.reach = 1.0;
        }
        _ => return Err("pose: stand, walk, reach, swing, crawl, crouch or air".into()),
    }
    Ok(a)
}

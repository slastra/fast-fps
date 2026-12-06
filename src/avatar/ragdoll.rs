//! Death ragdolls.
//!
//! When a player dies, each machine builds a physics copy of the body in the
//! exact pose it had: one rigid body per bone, joined the way the skeleton
//! says (ball joints at the spine, neck, shoulders and hips; hinges at the
//! elbows and knees), then shoves it the way the killing shot was going.
//!
//! Ragdolls are cosmetic. They aren't replicated, they collide only with the
//! world, and bullets and players pass through them.

use std::collections::VecDeque;

use avian3d::prelude::*;
use bevy::prelude::*;
use rand::Rng;

use super::rig::{ARM, AvatarRig, BONE_COUNT, Bone, JointKind, LEG, SKELETON};
use crate::{
    config::{MAX_BODIES, MAX_RAGDOLLS, RAGDOLL_SECS, RAGDOLL_SETTLE_SECS},
    physics::Layer,
    render::no_shadow,
    weapon::{self, WeaponKind},
};

/// How long a corpse takes to sink into the ground, and how far it goes.
const SINK_SECS: f32 = 2.5;
const SINK_DEPTH: f32 = 0.8;

/// Live ragdolls, oldest first.
#[derive(Resource, Default)]
pub struct Ragdolls(VecDeque<Entity>);

#[derive(Component)]
pub struct Ragdoll {
    bodies: Vec<Entity>,
    joints: Vec<Entity>,
    age: f32,
    /// Out of the simulation, lying still.
    settled: bool,
}

/// A limb that came off a living body (`Mob::lost`), fading away as a
/// ragdoll does.
#[derive(Component)]
pub struct Severed;

/// Let `body`, a limb fallen off someone, age and fade like a ragdoll.
pub fn sever(commands: &mut Commands, list: &mut Ragdolls, body: Entity) {
    let limb = commands
        .spawn((
            Severed,
            Ragdoll {
                bodies: vec![body],
                joints: Vec::new(),
                age: 0.0,
                settled: false,
            },
        ))
        .id();
    list.0.push_back(limb);
}

/// A gun dropped by someone who died holding it.
#[derive(Component)]
pub struct DroppedGun;

pub struct Death {
    /// World position and rotation of every joint at the moment of death.
    pub frames: [(Vec3, Quat); BONE_COUNT],
    pub gun: (Vec3, Quat),
    /// The player's velocity when they died.
    pub velocity: Vec3,
    /// Direction the killing shot was traveling (zero for a suicide).
    pub dir: Vec3,
    pub point: Vec3,
    /// Speed the shot adds, in m/s.
    pub knock: f32,
    /// The gun the victim drops.
    pub held: WeaponKind,
}

/// How hard each weapon throws a body.
pub fn knock(weapon: WeaponKind) -> f32 {
    match weapon {
        WeaponKind::Glock => 2.0,
        WeaponKind::Mp5 => 2.5,
        WeaponKind::Ak => 3.5,
        WeaponKind::Shotgun => 7.5,
        WeaponKind::Sniper => 9.0,
        WeaponKind::Knife => 2.0,
        // A blast throws bodies hard, away from the grenade.
        WeaponKind::Grenade => 10.0,
        // A heavy lead ball.
        WeaponKind::Flintlock => 6.0,
    }
}

pub fn spawn(commands: &mut Commands, list: &mut Ragdolls, rig: &AvatarRig, death: Death) {
    let mut rng = rand::rng();
    let frames = death.frames;

    let carried = death.velocity.clamp_length_max(9.0) * 0.9;
    // Tumble the way the shot pushes: the top of the body goes with it.
    let tumble = Vec3::Y.cross(death.dir) * death.knock * 0.35;
    let layers = CollisionLayers::new(Layer::Ragdoll, Layer::World);

    let mut bodies = [Entity::PLACEHOLDER; BONE_COUNT];
    let mut parts = Vec::new();
    let mut joints = Vec::new();
    for (i, def) in SKELETON.iter().enumerate() {
        // A bone drawn with nothing (a crawler's legs) gets no body: posed
        // where nobody sees, it could start inside the ground and be flung.
        if !rig.parts.iter().any(|p| p.bone == def.bone) {
            continue;
        }
        let (pos, rot) = frames[i];
        // The player's box, sized to this skeleton: a limb to its bone's
        // length, the rest to its height.
        let main = &def.boxes[0];
        let (mut size, mut center) = (Vec3::from(main.size), Vec3::from(main.center));
        let k = match def.bone {
            Bone::UpperArmL | Bone::UpperArmR => rig.frame.arm.0 / ARM.0,
            Bone::ForearmL | Bone::ForearmR => rig.frame.arm.1 / ARM.1,
            Bone::ThighL | Bone::ThighR => rig.frame.leg.0 / LEG.0,
            Bone::ShinL | Bone::ShinR => rig.frame.leg.1 / LEG.1,
            _ => rig.frame.offset(Bone::Head).y / Bone::Head.offset().y,
        };
        size.y *= k;
        center.y *= k;

        // The part nearest the wound takes the full hit.
        let reach = (pos + rot * center).distance(death.point);
        let share = 0.45 + 0.55 * (-reach * reach / 0.12).exp();
        let jitter = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(-1.0..1.0),
            rng.random_range(-1.0..1.0),
        );
        let body = commands
            .spawn((
                Name::new(format!("Ragdoll {:?}", def.bone)),
                RigidBody::Dynamic,
                Transform::from_translation(pos).with_rotation(rot),
                Visibility::default(),
                Collider::compound(vec![(
                    center,
                    Quat::IDENTITY,
                    Collider::cuboid(size.x, size.y, size.z),
                )]),
                layers,
                LinearVelocity(carried + death.dir * death.knock * share + Vec3::Y * 1.2),
                AngularVelocity(tumble + jitter * 1.5),
                LinearDamping(0.1),
                AngularDamping(1.2),
                TransformInterpolation,
            ))
            .with_children(|body| {
                for part in rig.parts.iter().filter(|p| p.bone == def.bone) {
                    let mut e = body.spawn((
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(part.material.clone()),
                        Transform::from_translation(part.center),
                    ));
                    if part.glow {
                        e.insert(no_shadow());
                    }
                }
            })
            .id();
        bodies[i] = body;
        parts.push(body);

        let Some(parent) = def.parent else { continue };
        let parent = bodies[parent.index()];
        if parent == Entity::PLACEHOLDER {
            continue;
        }
        // Where the joint is in the parent's frame, as posed (the skeleton's
        // own sizes, whatever they are).
        let (parent_pos, parent_rot) = frames[def.parent.map_or(0, Bone::index)];
        let anchor = parent_rot.inverse() * (pos - parent_pos);
        let joint = match def.joint {
            JointKind::Root => continue,
            JointKind::Ball { swing, twist } => commands
                .spawn(
                    SphericalJoint::new(parent, body)
                        .with_local_anchor1(anchor)
                        .with_swing_limits(-swing, swing)
                        .with_twist_limits(-twist, twist),
                )
                .id(),
            JointKind::Hinge { min, max } => commands
                .spawn(
                    RevoluteJoint::new(parent, body)
                        .with_hinge_axis(Vec3::X)
                        .with_local_anchor1(anchor)
                        .with_angle_limits(min, max),
                )
                .id(),
        };
        joints.push(joint);
    }

    // The gun falls on its own, if it had one.
    if rig.armed {
        let (gun_pos, gun_rot) = death.gun;
        let material = MeshMaterial3d(rig.material.clone());
        let spin = Vec3::new(
            rng.random_range(-6.0..6.0),
            rng.random_range(-6.0..6.0),
            rng.random_range(-6.0..6.0),
        );
        let held = death.held;
        let dropped = commands
            .spawn((
                Name::new("Dropped gun"),
                DroppedGun,
                RigidBody::Dynamic,
                Transform::from_translation(gun_pos).with_rotation(gun_rot),
                Visibility::default(),
                Collider::compound(vec![(
                    Vec3::new(0.0, -0.02, -0.15),
                    Quat::IDENTITY,
                    Collider::cuboid(0.07, 0.18, 0.6),
                )]),
                layers,
                LinearVelocity(carried + death.dir * death.knock * 0.4 + Vec3::Y * 2.5),
                AngularVelocity(spin),
                AngularDamping(0.8),
                TransformInterpolation,
            ))
            .with_children(|body| {
                weapon::spawn_gun(body, held, &material);
            })
            .id();
        parts.push(dropped);
    }

    let ragdoll = commands
        .spawn(Ragdoll {
            bodies: parts,
            joints,
            age: 0.0,
            settled: false,
        })
        .id();
    list.0.push_back(ragdoll);
}

/// Shrink old ragdolls away, and the oldest early if there are too many.
pub fn age(
    time: Res<Time>,
    mut commands: Commands,
    mut list: ResMut<Ragdolls>,
    mut ragdolls: Query<(Entity, &mut Ragdoll)>,
    mut transforms: Query<&mut Transform>,
) {
    // Too many falling at once: the oldest come to rest now.
    let falling: Vec<Entity> = list
        .0
        .iter()
        .copied()
        .filter(|e| ragdolls.get(*e).is_ok_and(|(_, r)| !r.settled))
        .collect();
    for &entity in falling
        .iter()
        .take(falling.len().saturating_sub(MAX_RAGDOLLS))
    {
        if let Ok((_, mut ragdoll)) = ragdolls.get_mut(entity) {
            settle(&mut commands, &mut ragdoll);
        }
    }
    // Too many lying around: the oldest sink now.
    while list.0.len() > MAX_BODIES {
        if let Some(oldest) = list.0.pop_front()
            && let Ok((_, mut ragdoll)) = ragdolls.get_mut(oldest)
        {
            ragdoll.age = ragdoll.age.max(RAGDOLL_SECS);
        }
    }
    let dt = time.delta_secs();
    for (entity, mut ragdoll) in &mut ragdolls {
        ragdoll.age += dt;
        if ragdoll.age >= RAGDOLL_SETTLE_SECS && !ragdoll.settled {
            settle(&mut commands, &mut ragdoll);
        }
        if ragdoll.age < RAGDOLL_SECS {
            continue;
        }
        if ragdoll.age >= RAGDOLL_SECS + SINK_SECS {
            for body in &ragdoll.bodies {
                commands.entity(*body).try_despawn();
            }
            commands.entity(entity).despawn();
            list.0.retain(|e| *e != entity);
            continue;
        }
        // Sink into the ground.
        for body in &ragdoll.bodies {
            if let Ok(mut transform) = transforms.get_mut(*body) {
                transform.translation.y -= SINK_DEPTH / SINK_SECS * dt;
            }
        }
    }
}

/// Take a corpse out of the simulation, where it lies. (Moving or scaling
/// jointed bodies makes the solver blow up, so this comes first.)
fn settle(commands: &mut Commands, ragdoll: &mut Ragdoll) {
    if ragdoll.settled {
        return;
    }
    ragdoll.settled = true;
    for joint in ragdoll.joints.drain(..) {
        commands.entity(joint).try_despawn();
    }
    for body in &ragdoll.bodies {
        commands
            .entity(*body)
            .try_remove::<(RigidBody, Collider, TransformInterpolation)>();
    }
}

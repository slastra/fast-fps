//! Bodies for mobs (`Mob`): a game mode's enemies, drawn with the players'
//! skeleton. A mode gives each `kind` a look with [`MobLookAppExt::mob_look`],
//! and can give it [`VARIANTS`] bodies (`physique.rs`), one for each mob by
//! `Mob::variant`. Every mob with the same body shares one set of meshes, so
//! a crowd costs little more to build than a few.

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use rand::Rng;

use super::{
    anim::{AvatarAnim, Gait},
    physique::Variant,
    ragdoll::{self, Ragdolls},
    rig::{self, AvatarRig, Bone, Look, Shared},
};
use crate::{
    config::JUMP_HEIGHT,
    net::{Dead, Mob, Pose},
    physics::Layer,
};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<MobLooks>()
        .init_resource::<SharedRigs>()
        .add_observer(dress_mob)
        .add_systems(
            Update,
            (shed_limbs, follow_blockers.after(super::smooth_remote)),
        );
}

/// How mobs of one kind look, and carry themselves.
#[derive(Clone, Copy, Debug)]
pub struct MobLook {
    pub look: Look,
    /// Carry a gun (the held weapon's model), or go empty-handed.
    pub gun: bool,
    pub gait: Gait,
    /// Its kind's bodies, by number (below [`VARIANTS`]), each drawn in
    /// place of `look`'s shape and colors; or none, all of a kind alike.
    pub vary: Option<fn(u8) -> Variant>,
}

/// How many bodies a kind can have.
pub const VARIANTS: u8 = 8;

impl MobLook {
    /// Which body a mob with this `Mob::variant` gets.
    pub fn variant(&self, variant: u8) -> u8 {
        if self.vary.is_some() {
            variant % VARIANTS
        } else {
            0
        }
    }

    /// The look of body number `variant`.
    pub fn look_for(&self, variant: u8) -> Look {
        match self.vary {
            Some(vary) => {
                let v = vary(self.variant(variant));
                Look {
                    body: v.top,
                    trim: v.bottom,
                    physique: Some(v.physique),
                    ..self.look
                }
            }
            None => self.look,
        }
    }
}

#[derive(Resource, Default)]
pub struct MobLooks(HashMap<u8, MobLook>);

impl MobLooks {
    /// How mobs of `kind` look, if a mode has said.
    pub fn get(&self, kind: u8) -> Option<&MobLook> {
        self.0.get(&kind)
    }

    /// To change how mobs of `kind` look or move, for those drawn from now
    /// on (the `gait` tuning command).
    pub fn get_mut(&mut self, kind: u8) -> Option<&mut MobLook> {
        self.0.get_mut(&kind)
    }
}

/// What mobs with the same body share (by kind and variant), built with
/// the first of them.
#[derive(Resource, Default)]
pub struct SharedRigs(HashMap<(u8, u8), Shared>);

impl SharedRigs {
    /// The glowing material (eyes, and anything else that glows) every mob
    /// of `kind` shares, once one has been drawn, for a kind whose mobs all
    /// look alike. Change it to change them all.
    pub fn glow(&self, kind: u8) -> Option<&Handle<StandardMaterial>> {
        self.0.get(&(kind, 0)).and_then(Shared::glow)
    }
}

pub trait MobLookAppExt {
    /// Draw mobs of `kind` like this.
    fn mob_look(&mut self, kind: u8, look: MobLook) -> &mut Self;
}

impl MobLookAppExt for App {
    fn mob_look(&mut self, kind: u8, look: MobLook) -> &mut Self {
        self.world_mut()
            .get_resource_or_init::<MobLooks>()
            .0
            .insert(kind, look);
        self
    }
}

fn dress_mob(
    add: On<Add<Mob>>,
    mobs: Query<&Mob>,
    looks: Res<MobLooks>,
    mut shared: ResMut<SharedRigs>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(mob) = mobs.get(add.entity) else {
        return;
    };
    let grey = Color::srgb(0.45, 0.45, 0.45);
    let look = looks.0.get(&mob.kind).copied().unwrap_or(MobLook {
        look: Look::new(grey, grey.darker(0.14), Color::WHITE),
        gun: false,
        gait: Gait::default(),
        vary: None,
    });
    let variant = look.variant(mob.variant);
    let body = look.look_for(variant);
    let rig = rig::spawn_with(
        &mut commands,
        add.entity,
        u64::from(mob.kind) << 8 | u64::from(variant),
        body,
        look.gun,
        &mut meshes,
        &mut materials,
        Some(shared.0.entry((mob.kind, variant)).or_default()),
    );
    // Each mob favors its own side and is at its own point in its stride, so
    // a crowd doesn't move in step.
    let seed = add.entity.index().index().wrapping_mul(2_654_435_761);
    let mut anim = AvatarAnim::default();
    anim.gait = look.gait;
    anim.frame = body.frame();
    anim.side = if seed & 1 == 0 { 1.0 } else { -1.0 };
    anim.phase = (seed >> 8) as f32 / (1u32 << 24) as f32;
    commands.entity(add.entity).insert((rig, anim, Shed(0)));
    let (height, radius) = body.physique.map_or((1.8, 0.3), |p| (p.height, p.radius()));
    commands.spawn((
        Name::new("Mob body"),
        Blocker {
            mob: add.entity,
            height,
            radius,
            shape: None,
        },
        RigidBody::Kinematic,
        CollisionLayers::new(Layer::Mob, Layer::LocalBody),
        Transform::default(),
    ));
}

/// A mob's body as something solid: it stops the local player (and nothing
/// else; see `physics::Layer::Mob`), so you can't walk through a zombie.
/// Its own entity rather than the mob's, which on a host already carries
/// the server's hitbox; it follows the mob, standing, crouched or lying
/// down as the mob is, and goes when the mob dies.
#[derive(Component)]
struct Blocker {
    mob: Entity,
    height: f32,
    radius: f32,
    /// The shape it has now: standing, crouched or crawling.
    shape: Option<Stance>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stance {
    Standing,
    Crouched,
    Crawling,
}

impl Blocker {
    /// Its collider in a stance, around the mob's center, 0.9 m above its
    /// feet. Standing or crouched it reaches higher than a jump, so you
    /// can't jump over a zombie or land on its head.
    fn collider(&self, stance: Stance) -> Collider {
        let r = self.radius;
        let tall = |height: f32| {
            let height = height + JUMP_HEIGHT;
            Collider::compound(vec![(
                Vec3::Y * (height - 1.8) / 2.0,
                Quat::IDENTITY,
                Collider::capsule(r, (height - 2.0 * r).max(0.0)),
            )])
        };
        match stance {
            Stance::Standing => tall(self.height),
            Stance::Crouched => tall(self.height * 0.65),
            // Lying along the ground ahead of its hips, low enough to step
            // over.
            Stance::Crawling => Collider::compound(vec![(
                Vec3::new(0.0, -0.9 + 0.22, -0.3),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                Collider::capsule(0.22, 0.8),
            )]),
        }
    }
}

/// Each blocker goes where its mob is, in the shape it's in.
fn follow_blockers(
    mut blockers: Query<(Entity, &mut Blocker, &mut Transform)>,
    mobs: Query<(&Transform, &Pose, Has<Dead>), (With<Mob>, Without<Blocker>)>,
    mut commands: Commands,
) {
    for (entity, mut blocker, mut transform) in &mut blockers {
        let Ok((at, pose, false)) = mobs.get(blocker.mob) else {
            commands.entity(entity).despawn();
            continue;
        };
        if transform.translation != at.translation || transform.rotation != at.rotation {
            transform.translation = at.translation;
            transform.rotation = at.rotation;
        }
        let stance = if pose.has(Pose::CRAWL) {
            Stance::Crawling
        } else if pose.has(Pose::CROUCH) {
            Stance::Crouched
        } else {
            Stance::Standing
        };
        if blocker.shape != Some(stance) {
            blocker.shape = Some(stance);
            commands.entity(entity).insert(blocker.collider(stance));
        }
    }
}

/// The limbs a mob's body has already let go of (`Mob::lost`).
#[derive(Component)]
struct Shed(u8);

/// A limb lost (`Mob::lost`) comes off the body: its parts leave their
/// bones and fall together as one piece, which fades like a ragdoll. The
/// bones stay, unseen, so the body animates as before, and its ragdoll
/// leaves the limb out (it has no parts).
fn shed_limbs(
    mut mobs: Query<(&Mob, &mut AvatarRig, &mut Shed), Changed<Mob>>,
    children: Query<&Children>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &GlobalTransform)>,
    globals: Query<&GlobalTransform>,
    mut list: ResMut<Ragdolls>,
    mut commands: Commands,
) {
    let mut rng = rand::rng();
    for (mob, mut rig, mut shed) in &mut mobs {
        let new = mob.lost & !shed.0;
        shed.0 |= new;
        for (limb, upper, lower, side) in [
            (Mob::ARM_L, Bone::UpperArmL, Bone::ForearmL, -1.0),
            (Mob::ARM_R, Bone::UpperArmR, Bone::ForearmR, 1.0),
            (Mob::LEG_L, Bone::ThighL, Bone::ShinL, -1.0),
            (Mob::LEG_R, Bone::ThighR, Bone::ShinR, 1.0),
        ] {
            if new & limb == 0 {
                continue;
            }
            let Ok(top) = globals.get(rig.bones[upper.index()]) else {
                continue;
            };
            let from_top = top.affine().inverse();
            let (_, turn, at) = top.to_scale_rotation_translation();
            let body = commands
                .spawn((
                    Name::new("Severed limb"),
                    Transform::from_translation(at).with_rotation(turn),
                    Visibility::default(),
                ))
                .id();
            for bone in [upper, lower] {
                for child in children.get(rig.bones[bone.index()]).into_iter().flatten() {
                    let Ok((mesh, material, place)) = parts.get(*child) else {
                        continue;
                    };
                    commands.spawn((
                        Mesh3d(mesh.0.clone()),
                        MeshMaterial3d(material.0.clone()),
                        Transform::from_matrix(Mat4::from(from_top * place.affine())),
                        ChildOf(body),
                    ));
                    commands.entity(*child).despawn();
                }
            }
            rig.parts.retain(|p| p.bone != upper && p.bone != lower);
            let (length, radius) = if limb & Mob::LEGS != 0 {
                (rig.frame.leg.0 + rig.frame.leg.1, 0.08)
            } else {
                (rig.frame.arm.0 + rig.frame.arm.1, 0.06)
            };
            // Flung out from the side it came off, tumbling.
            let out = turn * Vec3::X * side;
            let spin = Vec3::new(
                rng.random_range(-5.0..5.0),
                rng.random_range(-5.0..5.0),
                rng.random_range(-5.0..5.0),
            );
            commands.entity(body).insert((
                RigidBody::Dynamic,
                Collider::compound(vec![(
                    Vec3::NEG_Y * length / 2.0,
                    Quat::IDENTITY,
                    Collider::capsule(radius, length),
                )]),
                CollisionLayers::new(Layer::Ragdoll, Layer::World),
                LinearVelocity(out * 1.6 + Vec3::Y * 1.8),
                AngularVelocity(spin),
                AngularDamping(1.0),
                TransformInterpolation,
            ));
            ragdoll::sever(&mut commands, &mut list, body);
        }
    }
}

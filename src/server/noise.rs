//! Server-only: noises, for a game mode's creatures to hear (survival's
//! zombies: `server/survival/hearing.rs`). Gunshots and knife swings are
//! written where they're handled (`combat.rs`), explosions from [`Boom`],
//! and running and landing here, from each player's `Pose`. Nothing is sent
//! to clients; players hear the sounds themselves (`sound/`).

use bevy::{platform::collections::HashMap, prelude::*};
use bevy_replicon::prelude::*;

use super::combat::Boom;
use crate::{
    config::{
        NOISE_BLAST, NOISE_HEAVY_GUN, NOISE_KNIFE, NOISE_LANDING, NOISE_LIGHT_GUN, NOISE_RIFLE,
        NOISE_RUN, NOISE_RUN_EVERY, NOISE_RUN_SPEED,
    },
    net::{Dead, Player, Pose},
    weapon::WeaponKind,
};

/// Something loud happened at `at`, heard up to `radius` meters away (less
/// through walls: that's up to the listener).
#[derive(Message, Clone, Copy, Debug)]
pub struct Noise {
    pub at: Vec3,
    pub radius: f32,
    /// Who made it, if anyone.
    pub from: Option<Entity>,
    pub kind: NoiseKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseKind {
    Gun,
    Knife,
    Blast,
    Steps,
    Landing,
    /// A creature calling the others (a zombie that has spotted someone).
    Alert,
}

impl Noise {
    /// A shot from `weapon` (or a knife swing) at `at`.
    pub fn of_weapon(weapon: WeaponKind, at: Vec3, from: Entity) -> Self {
        let (radius, kind) = match weapon {
            WeaponKind::Knife => (NOISE_KNIFE, NoiseKind::Knife),
            WeaponKind::Glock | WeaponKind::Mp5 => (NOISE_LIGHT_GUN, NoiseKind::Gun),
            WeaponKind::Ak | WeaponKind::Shotgun => (NOISE_RIFLE, NoiseKind::Gun),
            WeaponKind::Sniper | WeaponKind::Flintlock => (NOISE_HEAVY_GUN, NoiseKind::Gun),
            WeaponKind::Grenade => (NOISE_KNIFE, NoiseKind::Knife),
        };
        Self {
            at,
            radius,
            from: Some(from),
            kind,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_message::<Noise>().add_systems(
        Update,
        (booms, steps).run_if(in_state(ClientState::Disconnected)),
    );
}

/// Every explosion is loud.
fn booms(mut booms: MessageReader<Boom>, mut noise: MessageWriter<Noise>) {
    for boom in booms.read() {
        noise.write(Noise {
            at: boom.at,
            radius: NOISE_BLAST,
            from: Some(boom.attacker),
            kind: NoiseKind::Blast,
        });
    }
}

/// What a player's feet were last doing.
#[derive(Default)]
struct Feet {
    airborne: f32,
    since_step: f32,
}

/// Running on the ground is heard every [`NOISE_RUN_EVERY`] seconds, and
/// landing after a jump or a fall once. Crouching is quiet.
fn steps(
    time: Res<Time>,
    players: Query<(Entity, &Pose), (With<Player>, Without<Dead>)>,
    mut feet: Local<HashMap<Entity, Feet>>,
    mut noise: MessageWriter<Noise>,
) {
    let dt = time.delta_secs();
    feet.retain(|e, _| players.contains(*e));
    for (entity, pose) in &players {
        let f = feet.entry(entity).or_default();
        let at = pose.pos - Vec3::Y * 0.9;
        if pose.flags & Pose::AIR != 0 {
            f.airborne += dt;
            continue;
        }
        if f.airborne > 0.3 {
            noise.write(Noise {
                at,
                radius: NOISE_LANDING,
                from: Some(entity),
                kind: NoiseKind::Landing,
            });
        }
        f.airborne = 0.0;
        f.since_step += dt;
        let running = Vec2::new(pose.vel.x, pose.vel.z).length() > NOISE_RUN_SPEED;
        if running && pose.flags & Pose::CROUCH == 0 && f.since_step >= NOISE_RUN_EVERY {
            f.since_step = 0.0;
            noise.write(Noise {
                at,
                radius: NOISE_RUN,
                from: Some(entity),
                kind: NoiseKind::Steps,
            });
        }
    }
}

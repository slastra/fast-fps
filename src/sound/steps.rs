//! Footsteps: yours, and every other player's from where they are. A step
//! sounds each [`STRIDE`] meters covered on the ground, on wood on the ramps
//! and the keep's roof and on dirt elsewhere, a little higher or lower each
//! time. Crouching is silent; landing from a jump thuds. (Zombies hear
//! running too, on the server: `server/noise.rs`.)
//!
//! Zombies (any `Mob`) shuffle, or drag themselves when they crawl, so a
//! horde coming round the side can be heard. Only the nearest are heard, at
//! most [`MOB_STEPS`] steps a second, or a horde would be a roar.

use avian3d::prelude::LinearVelocity;
use bevy::{platform::collections::HashMap, prelude::*};
use bevy_ahoy::CharacterControllerState;
use rand::Rng;

use super::{Sounds, faded, play_at_speed};
use crate::{
    debug::probe::Probe,
    net::{Dead, LocalId, Mob, Player, Pose},
    player::LocalPlayer,
    render::WorldCamera,
    world::RAMPS,
};

/// Meters between steps at a run.
const STRIDE: f32 = 2.6;
/// Slower than this (m/s) and steps don't sound.
const QUIET_BELOW: f32 = 1.5;
/// How loud your own steps are, and others' up close; how far theirs carry.
const MINE: f32 = 0.16;
const THEIRS: f32 = 0.5;
const RANGE: f32 = 25.0;
/// A zombie's shuffle and drag: meters between, how loud up close, how
/// far heard, and at most how many a second (the nearest first).
const MOB_STRIDE: f32 = 0.9;
const MOB_DRAG_STRIDE: f32 = 1.2;
const MOB_QUIET_BELOW: f32 = 0.4;
const MOB_LOUD: f32 = 0.3;
const MOB_RANGE: f32 = 18.0;
const MOB_STEPS: f32 = 6.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (my_steps, their_steps, mob_steps));
}

/// How far someone has walked since their last step, and whether they were
/// in the air (to thud when they land).
#[derive(Default)]
struct Gait {
    walked: f32,
    airborne: bool,
}

impl Gait {
    /// Moved `dt` at `vel`, on the ground or not, crouched or not: a step's
    /// loudness (1 for a step, more for a landing), if one sounds now.
    fn step(&mut self, vel: Vec3, ground: bool, crouched: bool, dt: f32) -> Option<f32> {
        self.step_by(vel, ground, crouched, dt, STRIDE, QUIET_BELOW)
    }

    /// The same, for feet that step every `stride` meters and make no sound
    /// slower than `quiet` m/s.
    fn step_by(
        &mut self,
        vel: Vec3,
        ground: bool,
        crouched: bool,
        dt: f32,
        stride: f32,
        quiet: f32,
    ) -> Option<f32> {
        let landed = ground && self.airborne;
        self.airborne = !ground;
        if landed {
            self.walked = 0.0;
            return Some(1.6);
        }
        let speed = Vec2::new(vel.x, vel.z).length();
        if !ground || crouched || speed < quiet {
            // Start the next walk with a step soon.
            self.walked = self.walked.max(stride * 0.7);
            return None;
        }
        self.walked += speed * dt;
        if self.walked < stride {
            return None;
        }
        self.walked -= stride;
        Some(1.0)
    }
}

/// Wooden underfoot: on a ramp, or up on the keep's half roof. `feet` is
/// where the feet are.
fn on_wood(feet: Vec3) -> bool {
    let roof = feet.y > 4.0 && feet.x > -6.8 && feet.x < 0.2 && feet.z.abs() < 6.8;
    roof || RAMPS.iter().any(|r| {
        let (low, high) = (Vec2::new(r.low.x, r.low.z), Vec2::new(r.high.x, r.high.z));
        let along = (high - low).normalize();
        let rel = Vec2::new(feet.x, feet.z) - low;
        let t = rel.dot(along) / low.distance(high);
        let surface = r.low.y + t.clamp(0.0, 1.0) * (r.high.y - r.low.y);
        (0.0..=1.0).contains(&t)
            && rel.perp_dot(along).abs() < r.width / 2.0
            && (feet.y - surface).abs() < 0.4
    })
}

fn sound(sounds: &Sounds, feet: Vec3) -> &Handle<AudioSource> {
    if on_wood(feet) {
        &sounds.step_wood
    } else {
        &sounds.step_dirt
    }
}

/// A step's pitch: a little different each time.
fn pitch() -> f32 {
    rand::rng().random_range(0.92..1.08)
}

fn my_steps(
    time: Res<Time>,
    me: Query<
        (&Transform, &LinearVelocity, &CharacterControllerState),
        (With<LocalPlayer>, Without<Dead>),
    >,
    sounds: Res<Sounds>,
    mut gait: Local<Gait>,
    mut commands: Commands,
) {
    let Ok((transform, vel, state)) = me.single() else {
        return;
    };
    let ground = state.grounded.is_some();
    if let Some(loud) = gait.step(vel.0, ground, state.crouching, time.delta_secs()) {
        let feet = transform.translation - Vec3::Y * 0.9;
        commands.spawn((
            AudioPlayer::new(sound(&sounds, feet).clone()),
            PlaybackSettings::DESPAWN
                .with_volume(bevy::audio::Volume::Linear(MINE * loud))
                .with_speed(pitch()),
        ));
    }
}

fn their_steps(
    time: Res<Time>,
    players: Query<(Entity, &Player, &Pose), Without<Dead>>,
    local: Res<LocalId>,
    ears: Query<&GlobalTransform, With<WorldCamera>>,
    sounds: Res<Sounds>,
    mut gaits: Local<HashMap<Entity, Gait>>,
    mut commands: Commands,
) {
    let Ok(ears) = ears.single() else {
        return;
    };
    let dt = time.delta_secs();
    gaits.retain(|e, _| players.contains(*e));
    for (entity, player, pose) in &players {
        if player.owner == local.0 {
            continue;
        }
        let ground = pose.flags & Pose::AIR == 0;
        let crouched = pose.flags & Pose::CROUCH != 0;
        let gait = gaits.entry(entity).or_default();
        if let Some(loud) = gait.step(pose.vel, ground, crouched, dt) {
            let feet = pose.pos - Vec3::Y * 0.9;
            let volume = faded(THEIRS * loud, ears.translation().distance(feet), RANGE);
            play_at_speed(&mut commands, sound(&sounds, feet), volume, feet, pitch());
        }
    }
}

/// Zombies' feet, the nearest first, within the budget.
#[allow(clippy::too_many_arguments)]
fn mob_steps(
    time: Res<Time>,
    mobs: Query<(Entity, &Pose), (With<Mob>, Without<Dead>)>,
    ears: Query<&GlobalTransform, With<WorldCamera>>,
    sounds: Res<Sounds>,
    mut gaits: Local<HashMap<Entity, Gait>>,
    // Steps that may still sound this second (a few saved up at most).
    mut budget: Local<f32>,
    probe: Option<ResMut<Probe>>,
    mut heard: Local<u32>,
    mut commands: Commands,
) {
    let Ok(ears) = ears.single() else {
        return;
    };
    let ears = ears.translation();
    let dt = time.delta_secs();
    *budget = (*budget + MOB_STEPS * dt).min(2.0);
    gaits.retain(|e, _| mobs.contains(*e));
    let mut due: Vec<(f32, Vec3, bool, f32)> = Vec::new();
    for (entity, pose) in &mobs {
        let ground = pose.flags & Pose::AIR == 0;
        let crawls = pose.flags & Pose::CRAWL != 0;
        let stride = if crawls { MOB_DRAG_STRIDE } else { MOB_STRIDE };
        let gait = gaits.entry(entity).or_default();
        let Some(loud) = gait.step_by(pose.vel, ground, false, dt, stride, MOB_QUIET_BELOW) else {
            continue;
        };
        let feet = pose.pos - Vec3::Y * 0.9;
        let d = ears.distance(feet);
        if d < MOB_RANGE {
            due.push((d, feet, crawls, loud));
        }
    }
    due.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, feet, crawls, loud) in due {
        if *budget < 1.0 {
            break;
        }
        *budget -= 1.0;
        *heard += 1;
        let sound = if crawls {
            &sounds.zombie_drag
        } else {
            &sounds.zombie_step
        };
        let volume = faded(MOB_LOUD * loud, d, MOB_RANGE);
        let pitch = rand::rng().random_range(0.85..1.0);
        play_at_speed(&mut commands, sound, volume, feet, pitch);
    }
    if let Some(mut probe) = probe {
        probe.set("zombie_steps", *heard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_each_stride_and_none_crouched() {
        let mut gait = Gait::default();
        let run = Vec3::new(12.0, 0.0, 0.0);
        let steps = (0..120)
            .filter(|_| gait.step(run, true, false, 1.0 / 60.0).is_some())
            .count();
        // 24 m in two seconds: about one step every 2.6 m.
        assert!((8..=10).contains(&steps), "{steps}");
        let quiet = (0..120)
            .filter(|_| gait.step(run, true, true, 1.0 / 60.0).is_some())
            .count();
        assert_eq!(quiet, 0);
    }

    #[test]
    fn landing_thuds() {
        let mut gait = Gait::default();
        gait.step(Vec3::ZERO, false, false, 0.1);
        assert_eq!(gait.step(Vec3::ZERO, true, false, 0.1), Some(1.6));
    }

    #[test]
    fn wood_on_the_ramps_and_roof() {
        let ramp = &RAMPS[1];
        let mid = (ramp.low + ramp.high) / 2.0;
        assert!(on_wood(mid));
        assert!(on_wood(Vec3::new(-3.0, 4.9, 0.0)));
        assert!(!on_wood(Vec3::new(0.0, 0.0, 15.0)));
    }
}

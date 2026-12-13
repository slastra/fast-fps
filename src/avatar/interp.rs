//! Drawing mobs a moment in the past, on a client. The server sends each
//! mob's [`MobState`] only now and then (`server/netmob.rs`), and packets
//! arrive unevenly or not at all. Each state carries the server's game time
//! it's from (`MobState::at`), and every mob is drawn [`NET_INTERP_SECS`]
//! behind the newest time heard, between the two states around that moment
//! (Glenn Fiedler's "Snapshot Interpolation"). Past the newest state a mob
//! carries on along its velocity for a little while, then holds.
//!
//! The server time of the mobs on screen ([`ServerClock::shown`]) goes with
//! every shot, so the server judges it against the mobs as this screen
//! showed them (`server/lagcomp.rs`). The result is written to the mob's
//! `Pose` and `Transform`, which everything else reads as before.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::prelude::*;

use crate::{
    config::{NET_EXTRAPOLATE_SECS, NET_INTERP_SECS},
    net::{Dead, MobState, Pose},
};

/// The server's game clock as this client hears it, in milliseconds. It
/// starts from the first stamp heard and counts on past `MobState::WRAP`.
#[derive(Resource, Default, Debug)]
pub struct ServerClock {
    /// The newest time heard, carried on by the time since. 0: not running.
    now: f64,
    /// How far the newest time heard is ahead of `now` (behind if negative).
    behind: f64,
    /// The time mobs are drawn at this frame.
    view: f64,
    /// The time of the mobs on screen, the last frame drawn, as the server
    /// counts it (wrapped); `None` when not a client. A shot goes with this
    /// (`Fire::view`), since it's what the player aimed at.
    pub shown: Option<f64>,
}

/// How fast the clock may run fast or slow to catch up, as a fraction.
const WARP: f64 = 0.2;
/// How much of the gap it closes a second (before the cap).
const CATCH: f64 = 2.0;
/// Heard this far off (ms), the clock starts again from what it heard.
const RESET: f64 = 500.0;

impl ServerClock {
    /// `at` (a wrapped stamp) on this clock: the nearest way round from now.
    fn place(&self, at: u16) -> f64 {
        if self.now == 0.0 {
            at as f64
        } else {
            self.now + MobState::since(at as f64, self.now)
        }
    }

    /// A state stamped `at` (on this clock) just arrived.
    fn hear(&mut self, at: f64) {
        let off = at - self.now;
        if self.now == 0.0 || off.abs() > RESET {
            self.now = at;
            self.behind = 0.0;
        } else {
            self.behind = off;
        }
    }

    /// Time passes: `secs` seconds. The clock never jumps: it runs up to
    /// [`WARP`] fast or slow until it has caught up with what it hears, so
    /// every mob keeps moving at its own pace however unevenly states arrive.
    fn pass(&mut self, secs: f32) {
        if self.now == 0.0 {
            return;
        }
        let ms = secs as f64 * 1000.0;
        let catch = (self.behind * CATCH * secs as f64).clamp(-WARP * ms, WARP * ms);
        self.now += ms + catch;
        self.behind -= catch;
        self.view = self.now - NET_INTERP_SECS as f64 * 1000.0;
    }
}

/// Where mobs are drawn; a shot is fired before it, at what's on screen.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct DrawMobs;

/// Client-only: a mob's latest states, oldest first, each with its time on
/// [`ServerClock`], and how far it's drawn from where they put it: when a
/// new state moves where it should be (it turned while being carried on),
/// the difference is taken up here and fades, so the body glides over
/// instead of jumping.
#[derive(Component, Default)]
pub struct Snaps(VecDeque<(f64, MobState)>, Vec3);

/// How quickly a correction fades, a second.
const SETTLE: f32 = 10.0;
/// A correction bigger than this is a jump worth showing (a teleport).
const MAX_OFFSET: f32 = 1.5;
/// How many states a mob keeps: enough to reach back past the view at the
/// slowest a mob is sent.
const KEEP: usize = 12;

impl Snaps {
    fn push(&mut self, at: f64, state: MobState) {
        // Replicon sends a change again until it hears it arrived: the same
        // state with the same stamp.
        if self.0.back().is_some_and(|b| b.0 >= at) {
            return;
        }
        self.0.push_back((at, state));
        while self.0.len() > KEEP {
            self.0.pop_front();
        }
    }
}

/// The fastest any mob has been drawn moving across the ground from one
/// frame to the next, in m/s: a jump in what's drawn shows up here as an
/// impossible speed (the probe's `mob_fastest`). (Up and down is left out:
/// zombies really do hop up onto things.)
#[derive(Resource, Default)]
pub struct Drawn {
    pub fastest: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ServerClock>()
        .init_resource::<Drawn>()
        .add_systems(
            Update,
            (receive, advance, draw)
                .chain()
                .in_set(DrawMobs)
                .before(super::smooth_remote),
        );
}

/// New states into each mob's buffer; the newest time heard into the clock.
#[allow(clippy::type_complexity)]
fn receive(
    mut mobs: Query<(Entity, &MobState, Option<&mut Snaps>), (With<Remote>, Changed<MobState>)>,
    mut clock: ResMut<ServerClock>,
    mut commands: Commands,
) {
    let mut newest: Option<f64> = None;
    for (entity, state, snaps) in &mut mobs {
        let at = clock.place(state.at);
        newest = Some(newest.map_or(at, |n| n.max(at)));
        match snaps {
            Some(mut snaps) => {
                let view = clock.view;
                let before = sample(&snaps.0, view).map(|p| p.pos);
                snaps.push(at, *state);
                let after = sample(&snaps.0, view).map(|p| p.pos);
                if let (Some(before), Some(after)) = (before, after) {
                    snaps.1 += before - after;
                    if snaps.1.length() > MAX_OFFSET {
                        snaps.1 = Vec3::ZERO;
                    }
                }
            }
            None => {
                // Just arrived: drawn where it is until there's a second state.
                let mut snaps = Snaps::default();
                snaps.push(at, *state);
                let pose = state.pose();
                commands.entity(entity).insert((
                    snaps,
                    pose,
                    Transform::from_translation(pose.pos)
                        .with_rotation(Quat::from_rotation_y(pose.yaw)),
                ));
            }
        }
    }
    if let Some(at) = newest {
        clock.hear(at);
    }
}

fn advance(time: Res<Time>, state: Res<State<ClientState>>, mut clock: ResMut<ServerClock>) {
    if *state.get() != ClientState::Connected {
        *clock = ServerClock::default();
        return;
    }
    clock.pass(time.delta_secs());
}

fn draw(
    time: Res<Time>,
    mut clock: ResMut<ServerClock>,
    mut drawn: ResMut<Drawn>,
    mut mobs: Query<(&mut Snaps, &mut Pose, &mut Transform), (With<Remote>, Without<Dead>)>,
) {
    if clock.now == 0.0 {
        clock.shown = None;
        return;
    }
    clock.shown = Some(clock.view.rem_euclid(MobState::WRAP));
    let dt = time.delta_secs().max(1e-4);
    let settle = (-SETTLE * dt).exp();
    for (mut snaps, mut pose, mut transform) in &mut mobs {
        let Some(mut now) = sample(&snaps.0, clock.view) else {
            continue;
        };
        snaps.1 *= settle;
        now.pos += snaps.1;
        drawn.fastest = drawn
            .fastest
            .max((transform.translation - now.pos).xz().length() / dt);
        *pose = now;
        transform.translation = now.pos;
        transform.rotation = Quat::from_rotation_y(now.yaw);
    }
}

/// An angle brought into -π..π.
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Where a mob with these states is at `at` (ms on [`ServerClock`]):
/// between the two around it; before the first, the first; past the last,
/// carried on along its velocity for at most [`NET_EXTRAPOLATE_SECS`].
pub fn sample(snaps: &VecDeque<(f64, MobState)>, at: f64) -> Option<Pose> {
    let first = snaps.front()?;
    let Some(i) = snaps.iter().rposition(|s| s.0 <= at) else {
        return Some(first.1.pose());
    };
    let (when, state) = snaps[i];
    let was = state.pose();
    match snaps.get(i + 1) {
        Some(&(next_when, next)) => {
            let next = next.pose();
            let t = ((at - when) / (next_when - when)) as f32;
            Some(Pose {
                pos: was.pos.lerp(next.pos, t),
                yaw: was.yaw + wrap(next.yaw - was.yaw) * t,
                vel: was.vel.lerp(next.vel, t),
                ..was
            })
        }
        None => {
            let secs = (((at - when) / 1000.0) as f32).min(NET_EXTRAPOLATE_SECS);
            Some(Pose {
                pos: was.pos + was.vel * secs,
                ..was
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, vx: f32, yaw: f32) -> MobState {
        MobState::of(
            &Pose {
                pos: Vec3::new(x, 0.9, 0.0),
                vel: Vec3::new(vx, 0.0, 0.0),
                yaw,
                ..default()
            },
            0,
        )
    }

    #[test]
    fn a_mob_is_drawn_between_its_states_then_carried_on_a_little() {
        let snaps: VecDeque<_> = [(1000.0, at(0.0, 4.0, 0.0)), (1125.0, at(0.5, 4.0, 0.0))].into();
        // Halfway between.
        let mid = sample(&snaps, 1062.5).unwrap();
        assert!((mid.pos.x - 0.25).abs() < 0.02, "{}", mid.pos.x);
        // Before the first: the first.
        assert!(sample(&snaps, 900.0).unwrap().pos.x.abs() < 0.02);
        // 0.1 s past the last at 4 m/s: 0.4 m on.
        let on = sample(&snaps, 1225.0).unwrap();
        assert!((on.pos.x - 0.9).abs() < 0.02, "{}", on.pos.x);
        // Long past it: no further than the limit.
        let held = sample(&snaps, 3000.0).unwrap();
        assert!((held.pos.x - (0.5 + 4.0 * NET_EXTRAPOLATE_SECS)).abs() < 0.02);
    }

    #[test]
    fn a_state_sent_again_is_kept_once() {
        let mut snaps = Snaps::default();
        snaps.push(1000.0, at(0.0, 4.0, 0.0));
        snaps.push(1000.0, at(0.0, 4.0, 0.0));
        snaps.push(1125.0, at(0.5, 4.0, 0.0));
        assert_eq!(
            snaps.0.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![1000.0, 1125.0]
        );
    }

    #[test]
    fn a_turn_goes_the_short_way() {
        let snaps: VecDeque<_> = [(0.0, at(0.0, 0.0, 3.0)), (100.0, at(0.0, 0.0, -3.0))].into();
        let yaw = sample(&snaps, 50.0).unwrap().yaw;
        assert!(wrap(yaw - std::f32::consts::PI).abs() < 0.05, "{yaw}");
    }

    #[test]
    fn the_clock_follows_the_times_heard_without_jumping() {
        let mut clock = ServerClock::default();
        clock.hear(clock.place(1000));
        clock.pass(0.5);
        assert!((clock.now - 1500.0).abs() < 1e-6);
        // Heard ahead of it: it runs fast, never more than WARP.
        clock.hear(1600.0);
        let was = clock.now;
        clock.pass(1.0 / 60.0);
        let ran = clock.now - was;
        let frame = 1000.0 / 60.0;
        assert!(ran > frame && ran <= frame * (1.0 + WARP) + 1e-3, "{ran}");
        // Heard behind it: it slows, never runs backwards.
        let mut clock = ServerClock::default();
        clock.hear(1000.0);
        clock.hear(980.0);
        let was = clock.now;
        clock.pass(1.0 / 60.0);
        assert!(clock.now > was);
        // The view trails by the delay.
        assert!((clock.now - clock.view - NET_INTERP_SECS as f64 * 1000.0).abs() < 1e-6);
    }

    #[test]
    fn stamps_are_placed_past_the_wrap() {
        let mut clock = ServerClock::default();
        clock.hear(65_500.0);
        assert_eq!(clock.place(20), 65_556.0);
    }
}

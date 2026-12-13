//! Judging a shot against what the shooter saw. A client draws mobs a moment
//! in the past (`avatar/interp.rs`), and its shot reaches the server half a
//! ping later still; by then a running zombie is half a meter or more from
//! where it was aimed at. So the server keeps where each mob was over the
//! last [`NET_UNLAG_SECS`] ([`Trail`]), the client says what server time it
//! was drawing (`Fire::view`, on `MobState::at`'s clock), and the shot is
//! tested against the mobs as they were then (Valve's lag compensation). Players and dummies are
//! judged where they are: other players are drawn by smoothing, not on this
//! clock, and dummies hardly move.
//!
//! `sv_unlag 0` (console) turns it off, for tests to show the difference.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::prelude::*;

use crate::{
    config::NET_UNLAG_SECS,
    console::{ConsoleAppExt, ConsoleCommand, Print},
    net::{Mob, MobState, Pose},
};

/// Server-only: where a mob was each recent frame, by game time in
/// seconds, oldest first.
#[derive(Component, Default)]
pub struct Trail(VecDeque<(f64, Vec3, f32)>);

impl Trail {
    pub fn push(&mut self, secs: f64, pos: Vec3, yaw: f32) {
        if self.0.back().is_some_and(|b| b.0 >= secs) {
            return;
        }
        self.0.push_back((secs, pos, yaw));
        // Kept a little past the reach, so the oldest moment judged still
        // has a frame on each side.
        while self
            .0
            .front()
            .is_some_and(|f| f.0 < secs - NET_UNLAG_SECS as f64 - 0.1)
        {
            self.0.pop_front();
        }
    }

    /// Where it was at `secs`, between the two frames around it; before
    /// the oldest, the oldest; after the newest, `None` (it's where it is
    /// now).
    pub fn at(&self, secs: f64) -> Option<(Vec3, f32)> {
        let newest = self.0.back()?;
        if secs >= newest.0 {
            return None;
        }
        let mut after = newest;
        for here in self.0.iter().rev() {
            if here.0 <= secs {
                let span = after.0 - here.0;
                let t = if span > 0.0 {
                    ((secs - here.0) / span) as f32
                } else {
                    0.0
                };
                let yaw = here.2 + wrap(after.2 - here.2) * t;
                return Some((here.1.lerp(after.1, t), yaw));
            }
            after = here;
        }
        Some((after.1, after.2))
    }
}

/// An angle brought into -π..π.
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Whether shots are judged against what the shooter saw (`sv_unlag`).
#[derive(Resource)]
pub struct Unlag(pub bool);

impl Default for Unlag {
    fn default() -> Self {
        Self(true)
    }
}

/// The game time (seconds) a shot is judged at: what the shooter was
/// drawing (`view`, `MobState::at`'s wrapping milliseconds), no further back
/// than [`NET_UNLAG_SECS`]; `None` to judge it now (the host, offline, or
/// off).
pub fn judge_at(view: f64, now: f64, unlag: &Unlag) -> Option<f64> {
    if !unlag.0 || view < 0.0 {
        return None;
    }
    let now_ms = now * 1000.0;
    let then = now_ms + MobState::since(view, now_ms);
    Some((then / 1000.0).clamp(now - NET_UNLAG_SECS as f64, now))
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Unlag>()
        .add_systems(
            PostUpdate,
            record
                .before(ServerSystems::Send)
                .run_if(in_state(ServerState::Running)),
        )
        .add_systems(Update, command);
    app.console_command(
        "sv_unlag",
        "[0|1]",
        "judge shots at mobs where the shooter saw them (default 1)",
    );
}

fn record(
    time: Res<Time>,
    mut mobs: Query<(Entity, &Pose, Option<&mut Trail>), With<Mob>>,
    mut commands: Commands,
) {
    let tick = time.elapsed_secs_f64();
    for (entity, pose, trail) in &mut mobs {
        match trail {
            Some(mut trail) => trail.push(tick, pose.pos, pose.yaw),
            None => {
                let mut trail = Trail::default();
                trail.push(tick, pose.pos, pose.yaw);
                commands.entity(entity).insert(trail);
            }
        }
    }
}

fn command(
    mut commands: MessageReader<ConsoleCommand>,
    mut unlag: ResMut<Unlag>,
    mut print: MessageWriter<Print>,
) {
    for cmd in commands.read().filter(|c| c.name == "sv_unlag") {
        match cmd.args.first().map(String::as_str) {
            None => {}
            Some("0") => unlag.0 = false,
            Some("1") => unlag.0 = true,
            Some(other) => {
                print.write(Print::error(format!(
                    "sv_unlag takes 0 or 1, not '{other}'"
                )));
                continue;
            }
        }
        print.write(Print(format!("sv_unlag {}", unlag.0 as u8)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trail_gives_where_it_was_between_frames_and_keeps_only_the_reach() {
        let mut trail = Trail::default();
        for frame in 0..120 {
            let secs = 10.0 + frame as f64 / 60.0;
            trail.push(secs, Vec3::X * secs as f32, 0.0);
        }
        let newest = trail.0.back().unwrap().0;
        assert!(trail.0.front().unwrap().0 >= newest - NET_UNLAG_SECS as f64 - 0.1);
        let (pos, _) = trail.at(11.85).unwrap();
        assert!((pos.x - 11.85).abs() < 1e-3, "{}", pos.x);
        // Now: not rewound. Too old: the oldest kept.
        assert!(trail.at(newest).is_none());
        let (oldest, _) = trail.at(1.0).unwrap();
        assert_eq!(oldest.x, trail.0[0].1.x);
    }

    #[test]
    fn yaw_turns_the_short_way_round() {
        let mut trail = Trail::default();
        trail.push(1.0, Vec3::ZERO, 3.0);
        trail.push(1.1, Vec3::ZERO, -3.0);
        trail.push(1.2, Vec3::ZERO, -3.0);
        let (_, yaw) = trail.at(1.05).unwrap();
        assert!(wrap(yaw - std::f32::consts::PI).abs() < 0.01, "{yaw}");
    }

    #[test]
    fn a_shot_is_judged_no_further_back_than_the_reach() {
        let on = Unlag(true);
        let reach = NET_UNLAG_SECS as f64;
        assert_eq!(judge_at(-1.0, 100.0, &on), None);
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
        assert!(near(judge_at(99_900.0 % MobState::WRAP, 100.0, &on), 99.9));
        assert!(near(
            judge_at(90_000.0 % MobState::WRAP, 100.0, &on),
            100.0 - reach
        ));
        assert!(near(
            judge_at(100_050.0 % MobState::WRAP, 100.0, &on),
            100.0
        ));
        assert_eq!(judge_at(99_900.0, 100.0, &Unlag(false)), None);
    }
}

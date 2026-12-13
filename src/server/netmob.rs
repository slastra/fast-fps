//! Sending mobs without flooding anyone's connection. Every mob's `Pose`
//! changes every tick, and sending all of them all the time cost 190 KB/s a
//! client with 90 zombies, more than a home connection carries once
//! everything else is added. Instead each mob has a smaller [`MobState`],
//! and each tick at most [`NET_MOB_BUDGET`] of them are brought up to date,
//! the ones owed it most first (a priority accumulator, as in Glenn
//! Fiedler's "State Synchronization"): a mob near a player earns 4 a tick,
//! one farther off 2 or 1, and a mob whose flags changed (a swing starting)
//! jumps the queue. Replicon sends only what changed, so a mob left alone
//! this tick costs nothing. Clients draw mobs between the states they get
//! (`avatar/interp.rs`).

use bevy::prelude::*;
use bevy_replicon::{prelude::*, server::server_tick::ServerTick};

use crate::{
    config::{NET_MOB_BUDGET, NET_MOB_MID, NET_MOB_NEAR},
    net::{Mob, MobState, Player, Pose},
};

/// What a mob earns a tick when it's near a player.
const NEAR: f32 = 4.0;
/// A mob is sent once it's owed this much: a near one every tick if the
/// budget allows, a far one every fourth.
const SEND_AT: f32 = NEAR;
/// A change of flags is owed at once.
const FLAGS: f32 = 64.0;

/// Server-only: how much a mob is owed a send.
#[derive(Component, Default)]
pub struct Owed(f32);

pub(super) fn plugin(app: &mut App) {
    app.add_observer(first_state).add_systems(
        PostUpdate,
        send_mobs
            .before(ServerSystems::Send)
            .run_if(in_state(ServerState::Running))
            .run_if(resource_changed::<ServerTick>),
    );
}

/// A mob the server spawns goes out with its state, stamped now. (On a
/// client a mob arrives without a `Pose`, so this leaves it alone.)
fn first_state(
    add: On<Add<Mob>>,
    mobs: Query<&Pose, Without<Remote>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    if let Ok(pose) = mobs.get(add.entity) {
        commands.entity(add.entity).insert((
            MobState::of(pose, MobState::stamp(time.elapsed_secs_f64())),
            Owed::default(),
        ));
    }
}

/// What a mob `away` meters from the nearest player earns a tick.
pub fn earns(away: f32) -> f32 {
    if away < NET_MOB_NEAR {
        NEAR
    } else if away < NET_MOB_MID {
        NEAR / 2.0
    } else {
        NEAR / 4.0
    }
}

/// Which of the mobs owed `owed` (already including this tick) are sent:
/// those owed at least [`SEND_AT`], most owed first, at most `budget`.
pub fn pick(owed: &[f32], budget: usize) -> Vec<usize> {
    let mut due: Vec<usize> = (0..owed.len()).filter(|&i| owed[i] >= SEND_AT).collect();
    due.sort_by(|&a, &b| owed[b].total_cmp(&owed[a]));
    due.truncate(budget);
    due
}

#[allow(clippy::type_complexity)]
fn send_mobs(
    time: Res<Time>,
    players: Query<&Pose, (With<Player>, Without<Mob>)>,
    mut mobs: Query<(Entity, &Pose, &mut MobState, &mut Owed), With<Mob>>,
) {
    let at = MobState::stamp(time.elapsed_secs_f64());
    let players: Vec<Vec3> = players.iter().map(|p| p.pos).collect();
    let mut waiting = Vec::new();
    let mut owed = Vec::new();
    for (entity, pose, sent, mut was) in &mut mobs {
        let now = MobState::of(pose, at);
        if now.same(&sent) {
            // Nothing new to tell anyone.
            was.0 = 0.0;
            continue;
        }
        let away = players
            .iter()
            .map(|p| p.distance(pose.pos))
            .fold(f32::INFINITY, f32::min);
        was.0 += earns(away) + if now.flags != sent.flags { FLAGS } else { 0.0 };
        waiting.push((entity, now));
        owed.push(was.0);
    }
    for i in pick(&owed, NET_MOB_BUDGET) {
        let (entity, now) = waiting[i];
        if let Ok((_, _, mut sent, mut was)) = mobs.get_mut(entity) {
            *sent = now;
            was.0 = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `ticks` ticks of mobs earning `gains`, returning how often each
    /// was sent.
    fn run(gains: &[f32], budget: usize, ticks: usize) -> Vec<usize> {
        let mut owed = vec![0.0; gains.len()];
        let mut sent = vec![0; gains.len()];
        for _ in 0..ticks {
            for (o, g) in owed.iter_mut().zip(gains) {
                *o += g;
            }
            for i in pick(&owed, budget) {
                owed[i] = 0.0;
                sent[i] += 1;
            }
        }
        sent
    }

    #[test]
    fn the_budget_holds_near_mobs_go_more_often_and_none_starve() {
        // 90 zombies: 20 near, 40 middling, 30 far, over a second.
        let mut gains = vec![earns(5.0); 20];
        gains.extend(vec![earns(25.0); 40]);
        gains.extend(vec![earns(60.0); 30]);
        let sent = run(&gains, NET_MOB_BUDGET, 64);
        assert!(sent.iter().sum::<usize>() <= NET_MOB_BUDGET * 64);
        let (near, mid, far) = (sent[0], sent[20], sent[60]);
        assert!(near > mid && mid > far, "near {near}, mid {mid}, far {far}");
        // Even a far one is brought up to date several times a second.
        assert!(sent.iter().all(|&n| n >= 5), "{sent:?}");
    }

    #[test]
    fn a_few_mobs_are_all_sent_as_often_as_they_earn() {
        let sent = run(&[earns(5.0), earns(25.0), earns(60.0)], NET_MOB_BUDGET, 64);
        assert_eq!(sent, vec![64, 32, 16]);
    }

    #[test]
    fn a_change_of_flags_goes_first() {
        let mut owed = vec![30.0; NET_MOB_BUDGET + 5];
        owed[3] = 1.0 + FLAGS;
        owed[7] = 0.0;
        let picked = pick(&owed, NET_MOB_BUDGET);
        assert_eq!(picked[0], 3);
        assert!(!picked.contains(&7));
    }
}

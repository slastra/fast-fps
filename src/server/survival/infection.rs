//! Infection: every zombie blow that lands on a player is a bite
//! ([`Bitten`], up to `SURVIVAL_MAX_BITES`), and so is pressing up against
//! a zombie ([`touch`]) or standing in a bloater's goo (`goo.rs`). Each bite
//! drains a point
//! of health every `SURVIVAL_BITE_SECS` until it's cured: by the wave
//! ending, a medkit (`drops.rs`) or being revived (`downed.rs`). The drain
//! never takes the last point, so it wears a player down for the next blow
//! rather than downing them itself, and stops while they're down. The
//! Antibodies card halves it.

use bevy::prelude::*;

use super::{draft::Breather, drops::spawn_pickup, status::Status, zombies::Zombie};
use crate::{
    config::{
        PLAYER_RADIUS, SURVIVAL_BITE_SECS, SURVIVAL_MAX_BITES, SURVIVAL_TOUCH_BITE_SECS,
        SURVIVAL_TOUCH_SLACK,
    },
    console::{ConsoleAppExt, ConsoleCommand, Print},
    net::{Dead, Health, Out, Player, Pose},
    survival::{
        cards::{Build, Perk},
        protocol::{Bitten, Fallen, PickupKind},
    },
};

pub(super) fn plugin(app: &mut App) {
    app.add_message::<Bite>()
        .console_command(
            "bite",
            "[n]",
            "survival: n zombie bites on you now, 1 if not given (host)",
        )
        .console_command(
            "medkit",
            "[x z]",
            "survival: drop a medkit there, or at your feet (host)",
        );
}

/// Server-only: a zombie's blow landed on this player.
#[derive(Message, Clone, Copy)]
pub struct Bite(pub Entity);

/// Server-only: the health a player's bites have drained but not yet taken
/// (it goes a whole point at a time), whether they've been bitten at all
/// this run (Antibodies is offered only then), and the seconds until
/// touching a zombie, and standing in goo, can bite them again.
#[derive(Component, Default)]
pub struct Infection {
    owed: f32,
    pub ever: bool,
    touch_wait: f32,
    pub goo_wait: f32,
}

/// Whether bodies this far apart across the ground, and this far apart up
/// and down, are touching: a player's and a zombie's of `radius`.
pub fn touching(across: f32, up: f32, radius: f32) -> bool {
    across < PLAYER_RADIUS + radius + SURVIVAL_TOUCH_SLACK && up.abs() < 1.2
}

/// Pressing up against a zombie is a bite, at most every
/// `SURVIVAL_TOUCH_BITE_SECS`. A frozen one is ice, and doesn't bite.
#[allow(clippy::type_complexity)]
pub fn touch(
    time: Res<Time>,
    zombies: Query<(&Pose, &Zombie, &Status), Without<Dead>>,
    mut players: Query<
        (Entity, &Pose, &mut Infection),
        (With<Player>, With<Bitten>, Without<Fallen>, Without<Out>),
    >,
    mut bites: MessageWriter<Bite>,
) {
    let dt = time.delta_secs();
    for (player, at, mut infection) in &mut players {
        infection.touch_wait = (infection.touch_wait - dt).max(0.0);
        if infection.touch_wait > 0.0 {
            continue;
        }
        let touched = zombies.iter().any(|(pose, zombie, status)| {
            let across = (pose.pos - at.pos).with_y(0.0).length();
            !status.frozen() && touching(across, pose.pos.y - at.pos.y, zombie.radius)
        });
        if touched {
            bites.write(Bite(player));
            infection.touch_wait = SURVIVAL_TOUCH_BITE_SECS;
        }
    }
}

/// How much health `bites` drain in `dt` seconds.
pub fn drained(bites: u8, antibodies: bool, dt: f32) -> f32 {
    let rate = f32::from(bites) / SURVIVAL_BITE_SECS;
    rate * dt * if antibodies { 0.5 } else { 1.0 }
}

/// Take a whole point for each one owed, never the last.
fn take(health: f32, owed: &mut f32) -> f32 {
    let mut health = health;
    while *owed >= 1.0 {
        *owed -= 1.0;
        health = (health - 1.0).max(1.0_f32.min(health));
    }
    health
}

/// Bites landing.
pub fn bite(mut bites: MessageReader<Bite>, mut players: Query<(&mut Bitten, &mut Infection)>) {
    for Bite(victim) in bites.read() {
        if let Ok((mut bitten, mut infection)) = players.get_mut(*victim) {
            bitten.0 = (bitten.0 + 1).min(SURVIVAL_MAX_BITES);
            infection.ever = true;
        }
    }
}

/// The bites draining health, and the wave's end curing them.
#[allow(clippy::type_complexity)]
pub fn drain(
    time: Res<Time>,
    mut breathers: MessageReader<Breather>,
    mut players: Query<
        (
            &mut Bitten,
            &mut Infection,
            &mut Health,
            &Build,
            Has<Fallen>,
            Has<Out>,
        ),
        With<Player>,
    >,
) {
    let cured = breathers.read().count() > 0;
    let dt = time.delta_secs();
    for (mut bitten, mut infection, mut health, build, fallen, out) in &mut players {
        if cured {
            bitten.set_if_neq(Bitten(0));
        }
        if bitten.0 == 0 || fallen || out {
            infection.owed = 0.0;
            continue;
        }
        infection.owed += drained(bitten.0, build.has(Perk::Antibodies), dt);
        if infection.owed >= 1.0 {
            let after = take(health.0, &mut infection.owed);
            if after != health.0 {
                health.0 = after;
            }
        }
    }
}

/// `bite [n]` and `medkit [x z]`, for trying it out and for test scripts.
pub fn commands(
    mut cmds: MessageReader<ConsoleCommand>,
    mut hosts: Query<(&Player, &Pose, &mut Bitten, &mut Infection)>,
    mut print: MessageWriter<Print>,
    mut commands: Commands,
) {
    for cmd in cmds.read() {
        let num = |i: usize| cmd.args.get(i).and_then(|a| a.parse::<f32>().ok());
        let host = hosts.iter_mut().find(|h| h.0.owner == 0);
        match cmd.name.as_str() {
            "bite" => {
                let n = cmd.args.first().map_or(Some(1), |a| a.parse::<u8>().ok());
                match (n, host) {
                    (Some(n), Some((_, _, mut bitten, mut infection))) => {
                        bitten.0 = bitten.0.saturating_add(n).min(SURVIVAL_MAX_BITES);
                        infection.ever |= n > 0;
                    }
                    (None, _) => {
                        print.write(Print::error("bite takes a number of bites"));
                    }
                    (_, None) => {
                        print.write(Print::error("bite works on the host's player in survival"));
                    }
                }
            }
            "medkit" => {
                let at = match (num(0), num(1), host) {
                    (Some(x), Some(z), _) => Some(Vec3::new(x, 0.15, z)),
                    (None, _, Some((_, pose, ..))) => Some(pose.pos - Vec3::Y * 0.75),
                    _ => None,
                };
                match at {
                    Some(at) => spawn_pickup(&mut commands, PickupKind::Medkit, at),
                    None => {
                        print.write(Print::error(
                            "medkit takes x z, or drops at the host's feet",
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_pressed_together_touch_and_a_zombie_at_arms_length_does_not() {
        // A walker's body (0.22 m) against yours: they meet at 0.62 m.
        assert!(touching(0.62, 0.0, 0.22));
        assert!(touching(0.75, 0.3, 0.22));
        // Where a zombie stops to swing (90% of its 1.3 m reach).
        assert!(!touching(1.17, 0.0, 0.22));
        // Right below you, as you jump over: not touching.
        assert!(!touching(0.3, 1.5, 0.22));
    }

    #[test]
    fn bites_drain_a_point_at_a_time_and_never_the_last() {
        // One bite: a point every 3 s.
        let mut owed = 0.0;
        let mut health = 50.0;
        for _ in 0..(3 * 60) {
            owed += drained(1, false, 1.0 / 60.0);
            health = take(health, &mut owed);
        }
        assert!((49.0..=50.0).contains(&health), "{health}");
        // Five bites: five times as fast; Antibodies halves it.
        assert!((drained(5, false, 3.0) - 5.0).abs() < 1e-4);
        assert!((drained(5, true, 3.0) - 2.5).abs() < 1e-4);
        // Never below one, and one stays one.
        let mut owed = 10.0;
        assert_eq!(take(4.0, &mut owed), 1.0);
        assert!(owed < 1.0);
        let mut owed = 3.0;
        assert_eq!(take(1.0, &mut owed), 1.0);
        // Under one (a fallen player's 1 HP is the least there is) is left be.
        let mut owed = 1.0;
        assert_eq!(take(0.5, &mut owed), 0.5);
    }
}

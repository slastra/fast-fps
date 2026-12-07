//! The bloater's goo: as it walks it leaves a puddle every
//! `SURVIVAL_GOO_SPACING` meters, and a wide one where it bursts. Standing
//! in goo is a bite (`infection.rs`) every `SURVIVAL_GOO_BITE_SECS`, so a
//! bloater's trail closes off ground for the rest of the wave. The goo stays
//! until the wave ends, past `SURVIVAL_GOO_MAX` puddles the oldest drying up
//! first. Clients draw it (`survival/scene.rs`).

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use rand::Rng;

use super::{
    draft::Breather,
    infection::{Bite, Infection},
    zombies::Zombie,
};
use crate::{
    config::{SURVIVAL_GOO_BITE_SECS, SURVIVAL_GOO_BURST, SURVIVAL_GOO_MAX, SURVIVAL_GOO_SPACING},
    net::{Dead, Out, Player, Pose},
    server::rules::Died,
    survival::protocol::{BLOATER, Bitten, Fallen, Goo},
};

/// Server-only: the puddles, oldest first.
#[derive(Resource, Default)]
pub struct Puddles(pub VecDeque<Entity>);

/// Server-only: where a bloater last left goo (its feet).
#[derive(Component)]
pub struct Dripped(Vec3);

/// Where a body standing at `pos` (its middle, 0.9 m up) has its feet.
fn feet(pos: Vec3) -> Vec3 {
    pos - Vec3::Y * 0.9
}

/// Whether feet at `feet` are standing in `goo`: inside its round, and on
/// the ground it's on rather than jumping over it.
pub fn in_goo(feet: Vec3, goo: &Goo) -> bool {
    (feet - goo.pos).with_y(0.0).length() < goo.size && (feet.y - goo.pos.y).abs() < 0.4
}

/// A puddle of goo `size` meters round at `pos`, drying up the oldest if
/// there are too many.
fn spill(commands: &mut Commands, puddles: &mut Puddles, pos: Vec3, size: f32) {
    let entity = commands
        .spawn((Name::new("Goo"), Replicated, Goo { pos, size }))
        .id();
    puddles.0.push_back(entity);
    while puddles.0.len() > SURVIVAL_GOO_MAX {
        if let Some(old) = puddles.0.pop_front() {
            commands.entity(old).try_despawn();
        }
    }
}

/// Bloaters leave goo as they go.
#[allow(clippy::type_complexity)]
pub fn drip(
    mut bloaters: Query<(Entity, &Zombie, &Pose, Option<&mut Dripped>), Without<Dead>>,
    mut puddles: ResMut<Puddles>,
    mut commands: Commands,
) {
    let mut rng = rand::rng();
    for (entity, zombie, pose, dripped) in &mut bloaters {
        if zombie.kind != BLOATER {
            continue;
        }
        let at = feet(pose.pos);
        match dripped {
            None => {
                commands.entity(entity).insert(Dripped(at));
            }
            Some(mut last) => {
                if (at - last.0).with_y(0.0).length() >= SURVIVAL_GOO_SPACING {
                    last.0 = at;
                    spill(&mut commands, &mut puddles, at, rng.random_range(0.45..0.7));
                }
            }
        }
    }
}

/// A bloater that bursts leaves a wide puddle.
pub fn burst(
    mut deaths: MessageReader<Died>,
    bloaters: Query<(&Zombie, &Pose)>,
    mut puddles: ResMut<Puddles>,
    mut commands: Commands,
) {
    for died in deaths.read() {
        if let Ok((zombie, pose)) = bloaters.get(died.victim)
            && zombie.kind == BLOATER
        {
            spill(
                &mut commands,
                &mut puddles,
                feet(pose.pos),
                SURVIVAL_GOO_BURST,
            );
        }
    }
}

/// Standing in goo is a bite, at most every `SURVIVAL_GOO_BITE_SECS`; the
/// first step in bites at once.
#[allow(clippy::type_complexity)]
pub fn infect(
    time: Res<Time>,
    goo: Query<&Goo>,
    mut players: Query<
        (Entity, &Pose, &mut Infection),
        (With<Player>, With<Bitten>, Without<Fallen>, Without<Out>),
    >,
    mut bites: MessageWriter<Bite>,
) {
    let dt = time.delta_secs();
    for (player, pose, mut infection) in &mut players {
        infection.goo_wait = (infection.goo_wait - dt).max(0.0);
        if infection.goo_wait > 0.0 {
            continue;
        }
        if goo.iter().any(|g| in_goo(feet(pose.pos), g)) {
            bites.write(Bite(player));
            infection.goo_wait = SURVIVAL_GOO_BITE_SECS;
        }
    }
}

/// The wave ending dries it all up.
pub fn dry(
    mut breathers: MessageReader<Breather>,
    mut puddles: ResMut<Puddles>,
    mut commands: Commands,
) {
    if breathers.read().count() == 0 {
        return;
    }
    for entity in puddles.0.drain(..) {
        commands.entity(entity).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feet_in_the_puddle_are_in_it_and_a_jump_over_is_not() {
        let goo = Goo {
            pos: Vec3::new(2.0, 0.0, 3.0),
            size: 0.6,
        };
        assert!(in_goo(Vec3::new(2.4, 0.02, 3.0), &goo));
        assert!(!in_goo(Vec3::new(2.7, 0.0, 3.0), &goo));
        assert!(!in_goo(Vec3::new(2.0, 1.0, 3.0), &goo));
    }
}

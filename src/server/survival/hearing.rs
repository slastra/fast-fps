//! Server-only: zombies hearing noises (`server/noise.rs`). A zombie within
//! a noise's reach goes to look where it was made (`Mind::Investigate`),
//! unless it's after someone already. Through a wall a noise carries half
//! as far. A zombie with Keen Ears hears from half as far again. Shots from one gun count once a quarter second, however fast it
//! fires.
//!
//! Also publishes what zombies are thinking to the probe, for test scripts.

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};

use super::{
    nav::{Fields, NavGrid},
    zombies::{Mind, Zombie},
};
use crate::{
    config::PERK_KEEN_EARS,
    debug::probe::Probe,
    net::{Dead, Pose},
    physics::Layer,
    server::noise::{Noise, NoiseKind},
    survival::perks::KEEN_EARS,
};

/// Seconds between one gun's shots being heard.
const GUN_EVERY: f32 = 0.25;

/// Noises made and zombies that heard one, since the server started.
#[derive(Resource, Default)]
pub struct Heard {
    pub noises: u32,
    pub heard: u32,
}

pub fn hear(
    time: Res<Time>,
    mut noises: MessageReader<Noise>,
    spatial: SpatialQuery,
    mut zombies: Query<(Entity, &mut Zombie, &Pose), Without<Dead>>,
    mut last: Local<HashMap<Entity, f32>>,
    mut tally: ResMut<Heard>,
) {
    let now = time.elapsed_secs();
    let walls = SpatialQueryFilter::from_mask(Layer::World);
    for noise in noises.read() {
        if noise.kind == NoiseKind::Gun
            && let Some(from) = noise.from
        {
            if last.get(&from).is_some_and(|&t| now - t < GUN_EVERY) {
                continue;
            }
            last.insert(from, now);
        }
        tally.noises += 1;
        let spot = spot_of(noise);
        for (entity, mut zombie, pose) in &mut zombies {
            if noise.from == Some(entity) || zombie.mind.hunting() {
                continue;
            }
            let d = pose.pos.distance(noise.at);
            let reach = if zombie.has(KEEN_EARS) {
                noise.radius * PERK_KEEN_EARS
            } else {
                noise.radius
            };
            if d > reach || (d > reach * 0.5 && muffled(&spatial, &walls, noise.at, pose.pos)) {
                continue;
            }
            zombie.hear(spot);
            tally.heard += 1;
        }
    }
    last.retain(|_, t| now - *t < 5.0);
}

/// Where on the ground a noise was made: under a gun's muzzle or a knife's
/// swing, under a zombie calling, or where it was.
fn spot_of(noise: &Noise) -> Vec3 {
    match noise.kind {
        NoiseKind::Gun | NoiseKind::Knife => noise.at - Vec3::Y * 1.5,
        NoiseKind::Alert => noise.at - Vec3::Y * 0.9,
        NoiseKind::Blast | NoiseKind::Steps | NoiseKind::Landing => noise.at,
    }
}

/// A wall between a noise and a zombie's ears.
fn muffled(spatial: &SpatialQuery, walls: &SpatialQueryFilter, from: Vec3, to: Vec3) -> bool {
    let from = from + Vec3::Y * 0.3;
    let ears = to + Vec3::Y * 0.6;
    let Ok(dir) = Dir3::new(ears - from) else {
        return false;
    };
    spatial
        .cast_ray(from, dir, from.distance(ears), true, walls)
        .is_some()
}

/// What zombies are thinking, for test scripts: how many have each mind
/// (`mind_advance`, `mind_hunt` ...); how far the nearest one looking into
/// a noise is from it (`spot_dist`); how many are up and how many pairs of
/// a kind are bunched together (`zombies_up`, `clumped`); noises made and
/// heard; the grid.
pub fn publish(
    probe: Option<ResMut<Probe>>,
    zombies: Query<(&Zombie, &Pose), Without<Dead>>,
    tally: Res<Heard>,
    grid: Option<Res<NavGrid>>,
    fields: Res<Fields>,
) {
    let Some(mut probe) = probe else {
        return;
    };
    for mind in ["advance", "drift", "investigate", "hunt", "frenzy"] {
        let n = zombies.iter().filter(|z| z.0.mind.name() == mind).count();
        probe.set(&format!("mind_{mind}"), n);
    }
    // How far the nearest zombie looking into a noise is from where it was.
    let spot = zombies
        .iter()
        .filter_map(|(z, pose)| match z.mind {
            Mind::Investigate { spot, .. } => {
                Some(Vec2::new(pose.pos.x - spot.x, pose.pos.z - spot.z).length())
            }
            _ => None,
        })
        .fold(99.0f32, f32::min);
    probe.set("spot_dist", format!("{spot:.1}"));
    // Zombies up, and pairs of a kind within a meter of each other (a
    // horde should be mixed, not in clumps of one kind).
    let up: Vec<(Vec3, u8)> = zombies.iter().map(|(z, p)| (p.pos, z.kind)).collect();
    let clumped = up
        .iter()
        .enumerate()
        .flat_map(|(i, a)| up[i + 1..].iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.1 == b.1 && a.0.distance(b.0) < 1.0)
        .count();
    probe.set("zombies_up", up.len());
    probe.set("clumped", clumped);
    probe.set("noises", tally.noises);
    probe.set("heard", tally.heard);
    probe.set("nav_nodes", grid.map_or(0, |g| g.nodes.len()));
    probe.set("nav_fields", fields.made);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::survival::zombies::Mind;

    #[test]
    fn noises_are_heard_on_the_ground_where_made() {
        let shot = Noise {
            at: Vec3::new(1.0, 1.6, 2.0),
            radius: 30.0,
            from: None,
            kind: NoiseKind::Gun,
        };
        assert!((spot_of(&shot).y - 0.1).abs() < 1e-4);
        // A zombie's own call is under it.
        let call = Noise {
            kind: NoiseKind::Alert,
            at: Vec3::new(0.0, 0.9, 0.0),
            ..shot
        };
        assert_eq!(spot_of(&call), Vec3::ZERO);
        assert_eq!(Mind::Advance.name(), "advance");
    }
}

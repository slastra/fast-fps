//! The cracks in the outer walls that zombies climb through, and the way
//! each one leads to the keep. Shared by the server (where zombies spawn and
//! walk) and every player's machine (where cracks are drawn).
//!
//! A crack is one of the level's bricked-up breaches (`BREACHES` in
//! `world/arena.rs`), opened: [`BreachPlugin`] hides its plug and lets
//! zombies, shots and grenades through, while still stopping players.
//! Zombies come from outside the wall and climb in through the hole.
//!
//! The map's middle is the walled keep (`world/arena.rs`), with doors on the
//! north, south and east sides and a solid west wall. Zombies find their way
//! to a door on the navigation grid (`server/survival/nav.rs`).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::protocol::Survival;
use crate::{
    physics::Layer,
    world::{Breach, breach},
};

/// One crack: where it is on the wall's inner face, which way is inward,
/// and the keep door ([`DOORS`]) its zombies head for once through.
pub struct Crack {
    pub at: Vec2,
    pub inward: Vec2,
    pub door: usize,
}

const fn crack(i: usize, door: usize) -> Crack {
    let (at, inward) = breach(i);
    Crack { at, inward, door }
}

const fn v(x: f32, z: f32) -> Vec2 {
    Vec2::new(x, z)
}

/// Outside each door, and just inside it.
const NORTH: [Vec2; 2] = [v(0.0, -9.0), v(0.0, -3.0)];
const SOUTH: [Vec2; 2] = [v(0.0, 9.0), v(0.0, 3.0)];
const EAST: [Vec2; 2] = [v(9.0, 0.0), v(3.0, 0.0)];

/// The keep's doors: a point outside each, and one inside.
pub const DOORS: [[Vec2; 2]; 3] = [NORTH, SOUTH, EAST];
const N: usize = 0;
const S: usize = 1;
const E: usize = 2;

/// In the order they open: the four beside the north and south doors first.
/// Each leads to the door nearest it (the west wall has none).
pub const CRACKS: [Crack; 12] = [
    crack(0, N),
    crack(1, S),
    crack(2, N),
    crack(3, S),
    crack(4, E),
    crack(5, S),
    crack(6, N),
    crack(7, S),
    crack(8, E),
    crack(9, S),
    crack(10, S),
    crack(11, E),
];

/// Where a zombie stands as it arrives at crack `i`: outside the wall,
/// in front of the hole, on the ground (collider-center height).
pub fn entry(i: usize) -> Vec3 {
    let c = &CRACKS[i];
    let p = c.at - c.inward * 2.0;
    Vec3::new(p.x, 0.9, p.y)
}

/// Opens and closes the breaches to match the run's open cracks, on every
/// machine (the server needs it for shots, each player for walking).
pub struct BreachPlugin;

impl Plugin for BreachPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, open_breaches);
    }
}

/// Add [`BreachPlugin`] unless it's there already (a host has both the
/// server's and the player's survival plugins).
pub fn add_breaches(app: &mut App) {
    if !app.is_plugin_added::<BreachPlugin>() {
        app.add_plugins(BreachPlugin);
    }
}

fn open_breaches(
    runs: Query<&Survival>,
    mut plugs: Query<(Entity, &Breach, Option<&mut Visibility>, Has<Collider>)>,
    mut shown: Local<u16>,
    mut commands: Commands,
) {
    let open = runs.single().map_or(0, |r| r.cracks);
    if open == *shown {
        return;
    }
    *shown = open;
    for (entity, breach, visibility, collider) in &mut plugs {
        let is_open = open & (1 << breach.0) != 0;
        if let Some(mut visibility) = visibility {
            visibility.set_if_neq(if is_open {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
        if collider {
            commands.entity(entity).insert(if is_open {
                CollisionLayers::new(Layer::Barrier, Layer::LocalBody)
            } else {
                CollisionLayers::new(Layer::World, LayerMask::ALL)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cracks_sit_on_the_walls_and_face_in() {
        for c in &CRACKS {
            let on_wall = c.at.x.abs() == 36.0 || c.at.y.abs() == 36.0;
            assert!(on_wall, "{:?}", c.at);
            // A step inward heads toward the middle.
            assert!((c.at + c.inward).length() < c.at.length());
        }
    }

    #[test]
    fn zombies_arrive_outside_the_hole() {
        for (i, c) in CRACKS.iter().enumerate() {
            let from = entry(i);
            let from = Vec2::new(from.x, from.z);
            assert!(from.length() > c.at.length() + 1.0, "crack {i}");
        }
    }

    #[test]
    fn every_door_is_inside_the_keep() {
        for d in DOORS {
            assert!(d[1].x.abs() < 6.0 && d[1].y.abs() < 6.0, "{d:?}");
        }
    }
}

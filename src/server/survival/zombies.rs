//! Zombies: how they come through the cracks, what they're after, how they
//! get there, and how they hit.
//!
//! Each zombie has a [`Mind`]. Through the wall it heads for the keep
//! (`Advance`); a noise it hears sends it to look (`Investigate`, from
//! `hearing.rs`); a player it sees within [`SIGHT`] meters it hunts, groaning
//! to call the others near it; one that has seen and heard nothing for a
//! while goes looking for the nearest player, slowly (`Drift`).
//!
//! It finds its way on the navigation grid (`nav.rs`): up ramps, through
//! doors and open cracks, down off ledges, round anything in the way. On the
//! way it keeps clear of other zombies and follows the ground with a ray
//! down, falling under the players' gravity off anything higher. The server
//! writes each zombie's `Pose`, which every machine draws.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_replicon::prelude::*;
use rand::Rng;

use super::{
    nav::{Fields, Goal, NavGrid, Wanted},
    status::Status,
};
use crate::{
    config::{
        GRAVITY, NOISE_ALERT, PERK_THICK_SKULL, SURVIVAL_ARMLESS_DAMAGE, SURVIVAL_DRIFT_SPEED,
        SURVIVAL_HEALTH_GROWTH, SURVIVAL_HORDE_HEALTH, SURVIVAL_LANE, SURVIVAL_LOOK_SECS,
        SURVIVAL_LOSE_SECS, SURVIVAL_MAX_ALIVE, SURVIVAL_ONE_ARM_DAMAGE, SURVIVAL_PACE_SPREAD,
        SURVIVAL_QUIET_SECS, SURVIVAL_SPAWN_SECS, SURVIVAL_ZOMBIE_STEP,
    },
    net::{Dead, Health, Mob, Out, Player, PlayerName, Pose, to_all},
    physics::Layer,
    server::{
        combat::{Armor, Hits},
        noise::{Noise, NoiseKind},
        players::{OwnHitbox, PlayerClient, hitbox, hitbox_shape},
    },
    survival::{
        cracks::{CRACKS, DOORS, entry},
        looks::{BLOATER_BODY, BRUTE_HEIGHT, BRUTE_NECK},
        perks::{self, ARMORED, FRENZY, THICK_SKULL, VIRULENT},
        protocol::{
            BLOATER, BRUTE, BRUTES, CRAWLER, Fallen, Flash, LEAPER, Perks, RUNNER, RUSH, WALKER,
        },
    },
    weapon::WeaponKind,
};

/// How far a zombie weaves either side of its way as it walks (radians).
const SWAY: f32 = 0.17;

/// How far a zombie sees a player (when the walls don't hide them).
const SIGHT: f32 = 18.0;
/// Close enough to a place it was going to: it's there.
const ARRIVE: f32 = 1.4;
/// Seconds a zombie looking into a noise keeps at it before giving up.
const INVESTIGATE_SECS: f32 = 20.0;
/// Moving less than this in [`STUCK_SECS`] while trying to: it's stuck, and
/// steps aside for [`DETOUR_SECS`].
const STUCK: f32 = 0.3;
const STUCK_SECS: f32 = 2.0;
const DETOUR_SECS: f32 = 1.0;
/// How quickly a zombie turns, radians a second.
const TURN: f32 = 7.0;
/// The steepest ground a zombie walks up: the up-component of its normal
/// (0.6 is about 53 degrees; the ramps are under 25).
const WALKABLE: f32 = 0.6;
/// How long a swing takes, and when in it the blow lands.
const SWING_SECS: f32 = 0.7;
const SWING_LANDS: f32 = 0.3;

/// What each kind of zombie is like, before the wave makes it tougher.
pub struct Kind {
    pub id: u8,
    pub name: &'static str,
    pub health: f32,
    pub speed: f32,
    pub damage: f32,
    pub reach: f32,
    /// Seconds between swings.
    pub cooldown: f32,
}

pub const KINDS: [Kind; 6] = [
    Kind {
        id: WALKER,
        name: "Walker",
        health: 80.0,
        speed: 2.2,
        damage: 15.0,
        reach: 1.3,
        cooldown: 1.2,
    },
    Kind {
        id: RUNNER,
        name: "Runner",
        health: 50.0,
        speed: 4.5,
        damage: 10.0,
        reach: 1.2,
        cooldown: 0.9,
    },
    Kind {
        id: BRUTE,
        name: "Brute",
        health: 400.0,
        speed: 1.6,
        damage: 35.0,
        reach: 1.6,
        cooldown: 1.8,
    },
    // Low and quick.
    Kind {
        id: CRAWLER,
        name: "Crawler",
        health: 35.0,
        speed: 3.4,
        damage: 8.0,
        reach: 1.2,
        cooldown: 0.8,
    },
    // Doesn't swing: bursts when it reaches you (`kinds.rs`). `damage` is
    // the burst's.
    Kind {
        id: BLOATER,
        name: "Bloater",
        health: 140.0,
        speed: 1.4,
        // At the middle; less farther out.
        damage: 50.0,
        reach: 1.3,
        cooldown: 0.0,
    },
    // Claws up close; leaps from farther (`kinds.rs`).
    Kind {
        id: LEAPER,
        name: "Leaper",
        health: 70.0,
        speed: 2.6,
        damage: 12.0,
        reach: 1.3,
        cooldown: 1.0,
    },
];

/// The pose a kind walks in: arms out, or crawling.
pub fn walking_flags(id: u8) -> u8 {
    if id == CRAWLER {
        Pose::CRAWL
    } else {
        Pose::REACH
    }
}

pub fn kind(id: u8) -> &'static Kind {
    KINDS.iter().find(|k| k.id == id).unwrap_or(&KINDS[0])
}

/// The mix of a wave: (kind, from wave, share). Walkers are the rest.
const MIX: [(u8, u16, f32); 5] = [
    (CRAWLER, 3, 0.12),
    (BLOATER, 4, 0.10),
    (RUNNER, 5, 0.20),
    (LEAPER, 8, 0.08),
    (BRUTE, 10, 0.08),
];

/// Which kind wave `n` sends next.
pub fn pick_kind(n: u16, rng: &mut impl Rng) -> u8 {
    let mut roll = rng.random::<f32>();
    for (id, from, share) in MIX {
        if n >= from {
            if roll < share {
                return id;
            }
            roll -= share;
        }
    }
    WALKER
}

/// Which kind a special wave sends next, if it sends its own mix: a rush
/// is all runners, brutes are a third brutes and the rest walkers.
fn special_kind(special: u8, rng: &mut impl Rng) -> Option<u8> {
    match special {
        RUSH => Some(RUNNER),
        BRUTES if rng.random::<f32>() < 0.33 => Some(BRUTE),
        BRUTES => Some(WALKER),
        _ => None,
    }
}

/// Wave `n`'s zombies, last to come first: `size` of them, each kind
/// spread evenly through the wave, so two of a kind come one after the
/// other only where there are too many of it to keep apart. A `special`
/// wave (`protocol::RUSH` ...) has its own mix.
pub fn fill_wave(n: u16, size: usize, special: u8, rng: &mut impl Rng) -> Vec<u8> {
    let mut counts: Vec<(u8, usize)> = Vec::new();
    for _ in 0..size {
        let id = special_kind(special, rng).unwrap_or_else(|| pick_kind(n, rng));
        match counts.iter_mut().find(|c| c.0 == id) {
            Some(c) => c.1 += 1,
            None => counts.push((id, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    let Some(&(most, many)) = counts.first() else {
        return Vec::new();
    };
    if many * 2 < size {
        return interleave(&counts, rng);
    }
    // Half or more of one kind: the others in order, and that kind shared
    // out as evenly as it goes into the gaps between them.
    let rest = interleave(&counts[1..], rng);
    let gaps = rest.len() + 1;
    let mut share = vec![many / gaps; gaps];
    let mut spare: Vec<usize> = (0..gaps).collect();
    for _ in 0..many % gaps {
        let k = rng.random_range(0..spare.len());
        share[spare.swap_remove(k)] += 1;
    }
    let mut queue = Vec::with_capacity(size);
    for (gap, &n) in share.iter().enumerate() {
        queue.extend(std::iter::repeat_n(most, n));
        if let Some(&id) = rest.get(gap) {
            queue.push(id);
        }
    }
    queue
}

/// Kinds and how many of each (none more than half), in an order with no
/// two of a kind together: each next at random, by how many of it are
/// left, but never the last one's kind, and a kind with half of what's
/// left right away (or it couldn't be kept apart).
fn interleave(counts: &[(u8, usize)], rng: &mut impl Rng) -> Vec<u8> {
    let mut left = counts.to_vec();
    let total: usize = left.iter().map(|c| c.1).sum();
    let mut queue: Vec<u8> = Vec::with_capacity(total);
    for remaining in (1..=total).rev() {
        let last = queue.last().copied();
        let open = |c: &(u8, usize)| c.1 > 0 && Some(c.0) != last;
        let pick = match left.iter().position(|c| open(c) && c.1 * 2 >= remaining) {
            Some(i) => i,
            None => {
                let weight: usize = left.iter().filter(|c| open(c)).map(|c| c.1).sum();
                if weight == 0 {
                    // Only the last one's kind is left: it can't be helped.
                    left.iter().position(|c| c.1 > 0).unwrap_or(0)
                } else {
                    let mut roll = rng.random_range(0..weight);
                    left.iter()
                        .position(|c| {
                            if !open(c) {
                                return false;
                            }
                            if roll < c.1 {
                                return true;
                            }
                            roll -= c.1;
                            false
                        })
                        .unwrap_or(0)
                }
            }
        };
        left[pick].1 -= 1;
        queue.push(left[pick].0);
    }
    queue
}

/// How many there are of the commonest kind in `queue`.
#[cfg(test)]
fn most_of_a_kind(queue: &[u8]) -> usize {
    (0..8u8)
        .map(|k| queue.iter().filter(|&&q| q == k).count())
        .max()
        .unwrap_or(0)
}

/// The fewest pairs of a kind side by side that `queue`'s kinds allow.
#[cfg(test)]
fn fewest_pairs(queue: &[u8]) -> usize {
    (2 * most_of_a_kind(queue)).saturating_sub(queue.len() + 1)
}

/// Health grows [`SURVIVAL_HEALTH_GROWTH`] a wave, speed 2% a wave (up to
/// a third more). Every kind has [`SURVIVAL_HORDE_HEALTH`] of its table
/// health.
pub fn scaled(k: &Kind, wave: u16) -> (f32, f32) {
    let w = wave.saturating_sub(1) as f32;
    (
        k.health * SURVIVAL_HORDE_HEALTH * (1.0 + SURVIVAL_HEALTH_GROWTH).powf(w),
        k.speed * (1.0 + 0.02 * w).min(1.33),
    )
}

/// What a zombie is after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mind {
    /// Just through the wall: to the keep, by the door its crack leads to.
    Advance,
    /// Nothing seen or heard for a while: toward the nearest player, slowly.
    Drift,
    /// To where it heard something (`spot`, on the ground), then a look
    /// round for `look` seconds.
    Investigate { spot: Vec3, look: f32 },
    /// After a player: straight at them in sight, else the way to them. It
    /// has gone `unseen` seconds without seeing them, last at `last`.
    Hunt {
        prey: Entity,
        unseen: f32,
        last: Vec3,
    },
    /// After whoever is nearest, wherever they are (the `zombie` command's).
    Frenzy,
}

impl Mind {
    pub fn name(&self) -> &'static str {
        match self {
            Mind::Advance => "advance",
            Mind::Drift => "drift",
            Mind::Investigate { .. } => "investigate",
            Mind::Hunt { .. } => "hunt",
            Mind::Frenzy => "frenzy",
        }
    }

    /// After someone already: noises don't distract it.
    pub fn hunting(&self) -> bool {
        matches!(self, Mind::Hunt { .. } | Mind::Frenzy)
    }
}

/// Server-only: a zombie's mind.
#[derive(Component)]
pub struct Zombie {
    pub kind: u8,
    pub crack: usize,
    pub mind: Mind,
    /// Seconds since it last saw or heard anything.
    pub quiet: f32,
    /// Where it was when it last checked it was getting somewhere, how long
    /// ago, and how long it has left stepping aside (and to which side).
    pub stuck_at: Vec3,
    pub stuck_for: f32,
    pub detour: f32,
    /// Where it's walking to this frame, on the ground (for `show_nav`).
    pub heading: Vec3,
    /// Its own ways, so a crowd isn't in step (and it has its own pace,
    /// in `speed`): how far to one side of the way it keeps (-1 to 1, of
    /// [`SURVIVAL_LANE`]), and the phase and rate of its weaving.
    pub lane: f32,
    pub sway: (f32, f32),
    pub speed: f32,
    pub yaw: f32,
    /// Seconds until it can swing again, and how far into a swing it is.
    pub cooldown: f32,
    pub swing: Option<f32>,
    /// A push it's taking (a shotgun's Slug Kick), applied as it walks.
    pub shove: Vec2,
    /// A leaper's leap (`kinds.rs`), and seconds until the next.
    pub leap: super::kinds::Leap,
    pub leap_wait: f32,
    /// Where a leap just landed, for `attack` to hurt whoever is there.
    pub slam: Option<Vec3>,
    /// Seconds left staggering from a hit: it barely moves.
    pub stagger: f32,
    /// How fast it's falling, m/s down (0 on the ground).
    pub fall: f32,
    /// What it would take to shoot off each limb (`limbs::LIMBS` order), or
    /// nothing for a kind that keeps them; and those it has lost
    /// (`Mob::LEGS` ...).
    pub limbs: Option<[f32; 4]>,
    pub lost: u8,
    /// Its body's height against a 1.8 m person's (`Physique::scale`): its
    /// limbs are found that much higher or lower (`limbs::limb_at`).
    pub scale: f32,
    /// The wave it came with, and its body (`survival::looks::variant`).
    pub wave: u16,
    pub variant: u8,
    /// Its perks (`survival::perks`), as on its replicated `Perks`.
    pub perks: u8,
    /// Its health when whole, and seconds since it was last hit.
    pub max_health: f32,
    pub unhit: f32,
}

impl Zombie {
    /// Change its mind for what it sees this frame (a player and where they
    /// are), after `dt` seconds; `prey_at` says where a player is now, if
    /// they're still up. True if it has just spotted someone.
    pub fn think(
        &mut self,
        at: Vec3,
        seen: Option<(Entity, Vec3)>,
        prey_at: impl Fn(Entity) -> Option<Vec3>,
        dt: f32,
    ) -> bool {
        self.quiet += dt;
        if let Some((prey, pos)) = seen {
            self.quiet = 0.0;
            if self.mind == Mind::Frenzy {
                return false;
            }
            let spotted = !self.mind.hunting();
            self.mind = Mind::Hunt {
                prey,
                unseen: 0.0,
                last: pos,
            };
            return spotted;
        }
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        match &mut self.mind {
            Mind::Hunt { prey, unseen, last } => {
                *unseen += dt;
                self.quiet = 0.0;
                // Down, gone, or out of sight too long: where it last saw them.
                if prey_at(*prey).is_none() || *unseen > SURVIVAL_LOSE_SECS {
                    self.mind = Mind::Investigate {
                        spot: *last - Vec3::Y * 0.9,
                        look: SURVIVAL_LOOK_SECS,
                    };
                }
            }
            Mind::Investigate { spot, look } => {
                if flat(at).distance(flat(*spot)) < ARRIVE * 1.2 {
                    *look -= dt;
                }
                if *look <= 0.0 || self.quiet > INVESTIGATE_SECS {
                    self.mind = Mind::Advance;
                }
            }
            Mind::Advance if self.quiet > SURVIVAL_QUIET_SECS => self.mind = Mind::Drift,
            _ => {}
        }
        false
    }

    /// It heard something at `spot` (on the ground): go and look, unless
    /// it's after someone already.
    pub fn hear(&mut self, spot: Vec3) {
        if self.mind.hunting() {
            return;
        }
        self.quiet = 0.0;
        self.mind = Mind::Investigate {
            spot,
            look: SURVIVAL_LOOK_SECS,
        };
    }

    pub fn has(&self, perk: u8) -> bool {
        perks::has(self.perks, perk)
    }

    /// Seconds between its swings: Frenzy swings faster below half health.
    pub fn cooldown(&self, health: f32) -> f32 {
        let k = kind(self.kind).cooldown;
        if self.has(FRENZY) && health < self.max_health * 0.5 {
            k / crate::config::PERK_FRENZY
        } else {
            k
        }
    }

    /// What its blows do, as many arms as it has left.
    pub fn damage(&self) -> f32 {
        let k = kind(self.kind).damage;
        match (self.lost & Mob::ARMS).count_ones() {
            0 => k,
            1 => k * SURVIVAL_ONE_ARM_DAMAGE,
            _ => k * SURVIVAL_ARMLESS_DAMAGE,
        }
    }
}

/// A crack by weight, other than those in `avoid` when there's another
/// open. `weights` isn't empty.
fn pick_crack(weights: &[(usize, f32)], avoid: &[Option<usize>], rng: &mut impl Rng) -> usize {
    let mut pool: Vec<(usize, f32)> = weights.to_vec();
    for a in avoid.iter().flatten() {
        if pool.len() > 1 {
            pool.retain(|w| w.0 != *a);
        }
    }
    let total: f32 = pool.iter().map(|w| w.1).sum();
    let mut roll = rng.random::<f32>() * total;
    pool.iter()
        .find(|w| {
            roll -= w.1;
            roll <= 0.0
        })
        .map_or(pool[0].0, |w| w.0)
}

/// The body of one of a kind's people (`survival::looks::variant`), for
/// kinds that are people standing up.
fn person(id: u8, variant: u8) -> Option<crate::avatar::physique::Physique> {
    matches!(id, WALKER | RUNNER).then(|| crate::survival::looks::variant(id, variant).physique)
}

/// Standing, as tall as its body: a player's 1.8 m capsule stretched or
/// squashed to `height`, the feet where they are.
fn standing_hitbox(height: f32) -> Collider {
    Collider::compound(vec![(
        Vec3::Y * (height - 1.8) / 2.0,
        Quat::IDENTITY,
        Collider::capsule(0.38, height - 0.76),
    )])
}

/// The brute, as its model stands: a 2 m body, its left hand hanging
/// beside it and its club arm, down to its knees, on its right (+x).
fn brute_hitbox() -> Collider {
    let up = |feet: f32| feet - 0.9;
    let capsule = |x: f32, bottom: f32, top: f32, radius: f32| {
        (
            Vec3::new(x, up((bottom + top) / 2.0), 0.0),
            Quat::IDENTITY,
            Collider::capsule(radius, top - bottom - 2.0 * radius),
        )
    };
    Collider::compound(vec![
        capsule(0.0, 0.0, BRUTE_HEIGHT, 0.34),
        capsule(0.48, 0.38, 1.66, 0.19),
        capsule(-0.44, 0.62, 1.62, 0.11),
    ])
}

/// The bloater: as tall as its model (1.5 m) and as round as its belly,
/// set forward where the belly is, the feet where they are.
fn bloater_hitbox() -> Collider {
    let (height, radius) = (1.5, 0.42);
    Collider::compound(vec![(
        Vec3::new(0.0, (height - 1.8) / 2.0, -0.1),
        Quat::IDENTITY,
        Collider::capsule(radius, height - 2.0 * radius),
    )])
}

/// A body lying along the ground, head first: a crawler's, or a zombie's
/// that lost a leg. Shoot low.
pub fn crawling_hitbox() -> Collider {
    Collider::compound(vec![(
        Vec3::new(0.0, -0.62, -0.15),
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        Collider::capsule(0.28, 0.8),
    )])
}

/// Server-only, for test scripts (`wave_size`): every wave this many
/// zombies, whoever is playing, instead of the usual number; and whether
/// they walk straight down their ways, at their kind's pace, coming
/// through the cracks [`STEADY_SPAWN_SECS`] apart.
#[derive(Resource, Default)]
pub struct FixedWave {
    pub size: Option<u16>,
    pub steady: bool,
}

/// Seconds between steady zombies coming through the cracks: far enough
/// apart for a script to shoot each down in turn.
const STEADY_SPAWN_SECS: f32 = 1.1;

/// Server-only: zombies waiting to come through the cracks this wave.
#[derive(Resource, Default)]
pub struct Spawner {
    pub queue: Vec<u8>,
    pub wave: u16,
    /// What's special about the wave (`protocol::RUSH` ...), the perks it
    /// may give out (`Survival::perks`), and the one that has just joined
    /// them, which about half the wave gets.
    pub special: u8,
    pub pool: u8,
    pub fresh: Option<u8>,
    pub timer: f32,
    /// Open cracks, and how often each is chosen (the Barricade perk lowers
    /// the one nearest whoever has it).
    pub weights: Vec<(usize, f32)>,
    /// The crack the last zombie came through, and the last each kind did
    /// (by kind id), so the next comes from somewhere else.
    pub last: Option<usize>,
    pub last_of: [Option<usize>; 8],
}

/// Bring the next queued zombie through a crack, when there's room.
pub fn spawn(
    time: Res<Time>,
    fixed: Res<FixedWave>,
    mut spawner: ResMut<Spawner>,
    alive: Query<(), (With<Zombie>, Without<Dead>)>,
    mut flash: MessageWriter<ToClients<Flash>>,
    mut commands: Commands,
) {
    spawner.timer -= time.delta_secs();
    if spawner.queue.is_empty()
        || spawner.timer > 0.0
        || alive.iter().count() >= SURVIVAL_MAX_ALIVE
        || spawner.weights.is_empty()
    {
        return;
    }
    spawner.timer = if fixed.steady {
        STEADY_SPAWN_SECS
    } else {
        SURVIVAL_SPAWN_SECS
    };
    let Some(id) = spawner.queue.pop() else {
        return;
    };
    let mut rng = rand::rng();
    let kind_last = spawner.last_of.get(id as usize).copied().flatten();
    let crack = pick_crack(&spawner.weights, &[spawner.last, kind_last], &mut rng);
    spawner.last = Some(crack);
    if let Some(slot) = spawner.last_of.get_mut(id as usize) {
        *slot = Some(crack);
    }
    let pos = entry(crack);
    let hole = CRACKS[crack].at;
    flash.write(to_all(Flash::Dust {
        at: Vec3::new(hole.x, 0.9, hole.y),
    }));
    let inward = CRACKS[crack].inward;
    let yaw = (-inward.x).atan2(-inward.y);
    let perks = super::perks::roll(spawner.pool, spawner.wave, spawner.fresh, &mut rng);
    spawn_zombie(
        &mut commands,
        Born {
            mind: Mind::Advance,
            yaw,
            variant: rng.random(),
            steady: fixed.steady,
            perks,
            // A rush is runners at half their health.
            health: if spawner.special == RUSH { 0.5 } else { 1.0 },
            ..Born::new(id, spawner.wave, crack, pos)
        },
    );
}

/// Everything about a zombie as it comes into the world.
#[derive(Clone, Copy, Debug)]
pub struct Born {
    /// Its kind, and the wave whose toughness it has.
    pub id: u8,
    pub wave: u16,
    /// The crack it came through (its way to the keep), where it is, which
    /// way it faces, and what it's thinking.
    pub crack: usize,
    pub pos: Vec3,
    pub yaw: f32,
    pub mind: Mind,
    /// Its body, of its kind's (`survival::looks::variant`).
    pub variant: u8,
    /// It walks at its kind's pace, straight down its way (for test scripts
    /// that aim along it).
    pub steady: bool,
    pub perks: u8,
    /// Its health against what the wave gives it.
    pub health: f32,
}

impl Born {
    pub fn new(id: u8, wave: u16, crack: usize, pos: Vec3) -> Self {
        Self {
            id,
            wave,
            crack,
            pos,
            yaw: 0.0,
            mind: Mind::Advance,
            variant: 0,
            steady: false,
            perks: 0,
            health: 1.0,
        }
    }
}

/// A zombie, as tough as its wave makes it.
pub fn spawn_zombie(commands: &mut Commands, born: Born) {
    let Born { id, variant, .. } = born;
    let mut zombie = commands.spawn(zombie(born));
    if perks::has(born.perks, THICK_SKULL) {
        zombie.insert(Armor {
            body: PERK_THICK_SKULL,
        });
    }
    match id {
        // People of every height: hit as tall as they are, the head where
        // this one's is.
        WALKER | RUNNER => {
            if let Some(body) = person(id, variant) {
                zombie.insert((
                    standing_hitbox(body.height),
                    OwnHitbox {
                        head_line: body.head_line(),
                    },
                ));
            }
        }
        // 2 m tall, its club arm hanging at its right (`looks::BRUTE_BODY`).
        BRUTE => {
            zombie.insert((
                brute_hitbox(),
                OwnHitbox {
                    head_line: BRUTE_NECK - 0.9,
                },
            ));
        }
        // Always crouched, ready to spring (1.1 m): hit as a crouching
        // player is.
        LEAPER => {
            zombie.insert((hitbox_shape(true), OwnHitbox { head_line: 0.12 }));
        }
        // A belly pushed out in front on short legs, 1.5 m tall, its head
        // where its body's is (`looks::BLOATER_BODY`).
        BLOATER => {
            zombie.insert((
                bloater_hitbox(),
                OwnHitbox {
                    head_line: BLOATER_BODY.head_line(),
                },
            ));
        }
        _ => {}
    }
    if id == CRAWLER {
        zombie.insert(crawling_hitbox());
    }
}

fn zombie(born: Born) -> impl Bundle {
    let Born {
        id,
        wave,
        crack,
        pos,
        yaw,
        mind,
        variant,
        steady,
        perks,
        health,
    } = born;
    let k = kind(id);
    let (whole, speed) = scaled(k, wave);
    let health = whole * health;
    let mut rng = rand::rng();
    let (pace, lane, sway) = if steady {
        (1.0, 0.0, (0.0, 0.0))
    } else {
        (
            1.0 + rng.random_range(-SURVIVAL_PACE_SPREAD..=SURVIVAL_PACE_SPREAD),
            rng.random_range(-1.0f32..=1.0),
            (
                rng.random_range(0.0..std::f32::consts::TAU),
                rng.random_range(0.6f32..1.4),
            ),
        )
    };
    let speed = speed * pace;
    (
        Name::new(k.name),
        Replicated,
        Mob {
            kind: id,
            flags: 0,
            lost: 0,
            variant,
        },
        PlayerName(k.name.into()),
        Health(health),
        Pose {
            pos,
            yaw,
            flags: walking_flags(id),
            ..default()
        },
        Transform::from_translation(pos),
        hitbox(),
        Zombie {
            kind: id,
            crack,
            mind,
            quiet: 0.0,
            stuck_at: pos,
            stuck_for: 0.0,
            detour: 0.0,
            heading: pos,
            lane,
            sway,
            speed,
            yaw,
            cooldown: 0.0,
            swing: None,
            shove: Vec2::ZERO,
            leap: default(),
            leap_wait: 0.5,
            slam: None,
            stagger: 0.0,
            fall: 0.0,
            limbs: super::limbs::limb_health(id, health),
            lost: 0,
            scale: match id {
                BRUTE => BRUTE_HEIGHT / 1.8,
                _ => person(id, variant).map_or(1.0, |p| p.scale()),
            },
            wave,
            variant,
            perks,
            max_health: health,
            unhit: 0.0,
        },
        Status::default(),
        Perks(perks),
    )
}

/// A player a zombie could go for.
struct Prey {
    entity: Entity,
    pos: Vec3,
}

/// The keep door crack `crack`'s zombies make for.
fn door_of(crack: usize) -> u8 {
    CRACKS[crack].door as u8
}

/// Where a zombie is going this frame.
enum Aim {
    /// Straight at this point (a player in sight, on its level), unless
    /// that walks it off a ledge: then by the way to them.
    At(Vec3, Option<Goal>),
    /// Along the field to `goal`, whose ground is at `feet`.
    Via(Goal, Vec3),
    /// Nowhere: it stands.
    Stay,
}

/// Walk every zombie where its mind sends it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn steer(
    time: Res<Time>,
    spatial: SpatialQuery,
    grid: Option<Res<NavGrid>>,
    fields: Res<Fields>,
    mut wanted: ResMut<Wanted>,
    mut zombies: Query<(Entity, &mut Zombie, &mut Pose, &Status), Without<Dead>>,
    players: Query<(Entity, &Pose), (With<Player>, Without<Zombie>, Without<Fallen>, Without<Out>)>,
    mut noise: MessageWriter<Noise>,
    mut flash: MessageWriter<ToClients<Flash>>,
    // Seconds until the next alert groan may be heard, so a horde spotting
    // someone isn't a choir.
    mut hush: Local<f32>,
) {
    let dt = time.delta_secs();
    *hush -= dt;
    let prey: Vec<Prey> = players
        .iter()
        .map(|(entity, pose)| Prey {
            entity,
            pos: pose.pos,
        })
        .collect();
    let prey_at = |e: Entity| prey.iter().find(|p| p.entity == e).map(|p| p.pos);
    let crowd: Vec<(Vec3, u8)> = zombies.iter().map(|z| (z.2.pos, z.1.kind)).collect();
    let now = time.elapsed_secs();
    let walls = SpatialQueryFilter::from_mask(Layer::World);
    let flat = |v: Vec3| Vec2::new(v.x, v.z);
    wanted.0.clear();
    let mut want = |goal: Goal, feet: Vec3| {
        if !wanted.0.iter().any(|w| w.0 == goal) {
            wanted.0.push((goal, feet));
        }
    };

    for (entity, mut zombie, mut pose, status) in &mut zombies {
        // A leaper mid-leap is moved by `kinds::leap`.
        if zombie.leap.busy() {
            continue;
        }
        let at = pose.pos;
        let dist = |p: &&Prey| p.pos.distance(at);
        let seen = prey
            .iter()
            .filter(|p| dist(p) < SIGHT && can_see(&spatial, &walls, at, p.pos))
            .min_by(|a, b| dist(a).total_cmp(&dist(b)));
        if zombie.think(at, seen.map(|p| (p.entity, p.pos)), prey_at, dt) {
            noise.write(Noise {
                at,
                radius: NOISE_ALERT,
                from: Some(entity),
                kind: NoiseKind::Alert,
            });
            if *hush <= 0.0 {
                *hush = 0.4;
                flash.write(to_all(Flash::Alert { at }));
            }
        }

        // Who it's after, and how it gets there.
        let target = match zombie.mind {
            Mind::Hunt { prey, .. } => prey_at(prey).map(|p| (prey, p)),
            Mind::Drift | Mind::Frenzy => prey
                .iter()
                .min_by(|a, b| dist(a).total_cmp(&dist(b)))
                .map(|p| (p.entity, p.pos)),
            _ => None,
        };
        let in_sight = |who: Entity| seen.is_some_and(|p| p.entity == who);
        let aim = match (zombie.mind, target) {
            (_, Some((who, p))) if in_sight(who) && (p.y - at.y).abs() < 1.0 => {
                Aim::At(p, Some(Goal::Player(who)))
            }
            (_, Some((who, p))) => Aim::Via(Goal::Player(who), p - Vec3::Y * 0.9),
            (Mind::Investigate { spot, .. }, _) => {
                match grid.as_ref().and_then(|g| g.node_at(spot)) {
                    Some(node) => Aim::Via(Goal::Spot(node), spot),
                    None => Aim::At(spot + Vec3::Y * 0.9, None),
                }
            }
            (Mind::Advance, _) => {
                let door = door_of(zombie.crack);
                let inside = DOORS[door as usize][1];
                if flat(at).distance(inside) < ARRIVE {
                    Aim::Stay
                } else {
                    Aim::Via(Goal::Door(door), Vec3::new(inside.x, 0.0, inside.y))
                }
            }
            _ => Aim::Stay,
        };
        // Where to step toward, whether that's off a ledge on purpose, and
        // whether it's following the grid (which keeps clear of walls).
        let mut drops = false;
        let mut on_path = false;
        // Straight on would step off a ledge: by the way there instead.
        let aim = match aim {
            Aim::At(p, Some(goal))
                if {
                    let ahead = (flat(p) - flat(at)).normalize_or_zero() * 0.6;
                    ground(&spatial, &walls, at + Vec3::new(ahead.x, 0.0, ahead.y))
                        .is_none_or(|f| f < at.y - SURVIVAL_ZOMBIE_STEP)
                } =>
            {
                Aim::Via(goal, p - Vec3::Y * 0.9)
            }
            aim => aim,
        };
        let goal = match aim {
            // Fanned out while far, closing in on them near.
            Aim::At(p, _) => {
                let to = flat(p) - flat(at);
                let fan = ((to.length() - 4.0) / 6.0).clamp(0.0, 1.0);
                Some(flat(p) + to.normalize_or_zero().perp() * lane(&zombie) * fan)
            }
            Aim::Via(goal, feet) => {
                want(goal, feet);
                let near = flat(feet).distance(flat(at)) < 2.0 && (feet.y + 0.9 - at.y).abs() < 1.0;
                let along = grid.as_ref().and_then(|g| {
                    let node = g.node_at(at - Vec3::Y * 0.9)?;
                    g.toward(fields.get(goal)?, node, at - Vec3::Y * 0.9)
                });
                match along {
                    Some((p, drop)) if !near => {
                        drops = drop;
                        on_path = true;
                        let p = match grid.as_ref() {
                            Some(g) if !drop => g.beside(at - Vec3::Y * 0.9, p, lane(&zombie)),
                            _ => p,
                        };
                        Some(flat(p))
                    }
                    _ => Some(flat(feet)),
                }
            }
            Aim::Stay => None,
        };

        let reach = kind(zombie.kind).reach;
        // Within reach of who it's after, and not above or below them (where
        // `attack` won't swing).
        let close = target.is_some_and(|(_, p)| {
            flat(p).distance(flat(at)) < reach * 0.9 && (p.y - at.y).abs() < 1.4
        });
        // Armored: chill doesn't slow it (frozen still stops it).
        let slowed = if zombie.has(ARMORED) && !status.frozen() {
            1.0
        } else {
            status.speed_scale()
        };
        let mut speed = zombie.speed * slowed;
        if zombie.mind == Mind::Drift {
            speed *= SURVIVAL_DRIFT_SPEED;
        }
        zombie.unhit += dt;
        if zombie.stagger > 0.0 {
            zombie.stagger -= dt;
            speed *= 0.25;
        }
        if close || zombie.swing.is_some() || goal.is_none() {
            speed = 0.0;
        }
        let goal = goal.unwrap_or(flat(at));
        zombie.heading = Vec3::new(goal.x, at.y - 0.9, goal.y);
        let mut dir = (goal - flat(at)).normalize_or_zero();
        if speed > 0.0 {
            // Weaving a little as it goes, unless it's jumping down.
            if !drops {
                let (phase, rate) = zombie.sway;
                dir = Vec2::from_angle(SWAY * (now * rate + phase).sin()).rotate(dir);
            }
            dir = unstick(&mut zombie, at, dir, dt);
            if !on_path {
                dir = avoid_walls(&spatial, &walls, at, dir);
            }
            dir = (dir + keep_apart(&crowd, at, zombie.kind)).normalize_or_zero();
        } else {
            zombie.stuck_for = 0.0;
            zombie.stuck_at = at;
        }
        let step = dir * speed * dt + std::mem::take(&mut zombie.shove);
        let mut next = at + Vec3::new(step.x, 0.0, step.y);
        // Where it would stand there. Nowhere (inside something taller than a
        // step, or off the map): it stays where it is.
        let mut floor = ground(&spatial, &walls, next).or_else(|| {
            next = at;
            ground(&spatial, &walls, at)
        });
        // It doesn't step off a ledge (the side of a ramp, a platform's edge)
        // unless its way goes down there: it waits for room.
        let on_ground = zombie.fall == 0.0;
        if !drops
            && on_ground
            && next != at
            && floor.is_none_or(|f| f < at.y - SURVIVAL_ZOMBIE_STEP)
        {
            next = at;
            floor = ground(&spatial, &walls, at);
        }
        match floor {
            Some(_) => (next.y, zombie.fall) = settle(at.y, floor, zombie.fall, dt),
            // Stuck in something where it stands: hold still rather than
            // sink through the floor.
            None => zombie.fall = 0.0,
        }

        // Face where it's going, or whoever it's about to hit.
        let face = match target {
            Some((_, p)) if close => (flat(p) - flat(at)).normalize_or_zero(),
            _ => dir,
        };
        if face != Vec2::ZERO {
            let want = (-face.x).atan2(-face.y);
            let turn = (want - zombie.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            zombie.yaw += turn.clamp(-TURN * dt, TURN * dt);
        }

        // Without a leg, it crawls.
        let mut flags = if zombie.lost & Mob::LEGS != 0 {
            Pose::CRAWL
        } else {
            walking_flags(zombie.kind)
        };
        if zombie.swing.is_some() {
            flags |= Pose::SWING;
        }
        let new = Pose {
            pos: next,
            yaw: zombie.yaw,
            pitch: 0.0,
            vel: (next - at) / dt.max(1e-4),
            flags,
        };
        if *pose != new {
            *pose = new;
        }
    }
}

/// Every [`STUCK_SECS`], check a zombie trying to move got somewhere; if it
/// didn't, it steps off to one side (either) for a moment. `detour` counts
/// down that moment, its sign the side.
fn unstick(zombie: &mut Zombie, at: Vec3, dir: Vec2, dt: f32) -> Vec2 {
    zombie.stuck_for += dt;
    if zombie.stuck_for > STUCK_SECS {
        if zombie.stuck_at.distance(at) < STUCK && zombie.detour == 0.0 {
            let side = if rand::rng().random::<bool>() {
                1.0
            } else {
                -1.0
            };
            zombie.detour = DETOUR_SECS * side;
        }
        zombie.stuck_for = 0.0;
        zombie.stuck_at = at;
    }
    if zombie.detour == 0.0 {
        return dir;
    }
    let side = zombie.detour.signum();
    zombie.detour = (zombie.detour.abs() - dt).max(0.0) * side;
    Vec2::from_angle(1.2 * side).rotate(dir)
}

/// No wall between a zombie's eyes and a player's chest.
pub(super) fn can_see(
    spatial: &SpatialQuery,
    walls: &SpatialQueryFilter,
    from: Vec3,
    to: Vec3,
) -> bool {
    let eye = from + Vec3::Y * 0.6;
    let chest = to + Vec3::Y * 0.3;
    let Ok(dir) = Dir3::new(chest - eye) else {
        return true;
    };
    spatial
        .cast_ray(eye, dir, eye.distance(chest), true, walls)
        .is_none()
}

/// Off the grid (heading straight for someone), turn away from what's just
/// ahead: three rays just above a step's height, straight on and 35 degrees
/// to each side. Take the clear side nearer the goal. A slope gentle enough
/// to walk up (a ramp) isn't in the way, nor is anything low enough to step
/// onto.
fn avoid_walls(spatial: &SpatialQuery, walls: &SpatialQueryFilter, at: Vec3, dir: Vec2) -> Vec2 {
    const LOOK: f32 = 1.3;
    let knee = at - Vec3::Y * (0.9 - SURVIVAL_ZOMBIE_STEP - 0.05);
    let blocked = |d: Vec2| {
        Dir3::new(Vec3::new(d.x, 0.0, d.y))
            .ok()
            .and_then(|ray| spatial.cast_ray(knee, ray, LOOK, true, walls))
            .is_some_and(|hit| hit.normal.y < WALKABLE)
    };
    if dir == Vec2::ZERO || !blocked(dir) {
        return dir;
    }
    let left = Vec2::from_angle(0.6).rotate(dir);
    let right = Vec2::from_angle(-0.6).rotate(dir);
    match (blocked(left), blocked(right)) {
        (false, _) => left,
        (true, false) => right,
        // Boxed in: sidestep square to the way it was going.
        (true, true) => dir.perp(),
    }
}

/// A gentle push away from other zombies within arm's reach, and at about
/// the same height (not one on a ramp above another). Its own `kind` it
/// keeps further from, and harder, so a clump of one kind breaks up.
fn keep_apart(crowd: &[(Vec3, u8)], at: Vec3, kind: u8) -> Vec2 {
    let mut push = Vec2::ZERO;
    for (other, other_kind) in crowd.iter().filter(|o| (o.0.y - at.y).abs() < 1.2) {
        let (room, force) = if *other_kind == kind {
            (1.1, 2.4)
        } else {
            (0.9, 1.5)
        };
        let d = Vec2::new(at.x - other.x, at.z - other.z);
        let len = d.length();
        if len > 0.01 && len < room {
            push += d / len * (room - len) * force;
        }
    }
    push
}

/// How far a zombie keeps to one side of its way, in meters.
fn lane(zombie: &Zombie) -> f32 {
    zombie.lane * SURVIVAL_LANE
}

/// The collider-center height for a body standing at `at`: the first
/// ground below a point a step above its feet, plus half its height. None
/// if that point is inside something (a wall, a crate taller than a step)
/// or there's no ground at all.
pub(super) fn ground(spatial: &SpatialQuery, walls: &SpatialQueryFilter, at: Vec3) -> Option<f32> {
    let from = Vec3::new(at.x, at.y - 0.9 + SURVIVAL_ZOMBIE_STEP, at.z);
    spatial
        .cast_ray(from, Dir3::NEG_Y, 80.0, true, walls)
        .filter(|hit| hit.distance > 0.0)
        .map(|hit| from.y - hit.distance + 0.9)
}

/// A zombie's height and fall speed after `dt`, from its height `y`, the
/// ground under it (`floor`) and how fast it was falling. It steps up onto
/// ground at or above it, and falls with gravity to ground below.
pub(super) fn settle(y: f32, floor: Option<f32>, fall: f32, dt: f32) -> (f32, f32) {
    match floor {
        Some(floor) if floor >= y - 0.02 => (floor, 0.0),
        // Down a ramp: follow it rather than skipping off it.
        Some(floor) if fall == 0.0 && y - floor < 0.12 => (floor, 0.0),
        floor => {
            let fall = fall + GRAVITY * dt;
            let y = y - fall * dt;
            match floor {
                Some(floor) if y <= floor => (floor, 0.0),
                _ => (y, fall),
            }
        }
    }
}

/// How many bites one of its blows gives: two for Virulent.
fn bites_per(zombie: &Zombie) -> usize {
    if zombie.has(VIRULENT) { 2 } else { 1 }
}

/// Swing at a player in reach; the blow lands partway through the swing.
#[allow(clippy::type_complexity)]
pub fn attack(
    time: Res<Time>,
    mut zombies: Query<(Entity, &mut Zombie, &Status), Without<Dead>>,
    players: Query<
        Entity,
        (
            With<Player>,
            With<PlayerClient>,
            Without<Fallen>,
            Without<Out>,
        ),
    >,
    bots: Query<
        Entity,
        (
            With<Player>,
            Without<PlayerClient>,
            Without<Fallen>,
            Without<Out>,
        ),
    >,
    mut hits: Hits,
    mut bites: MessageWriter<super::infection::Bite>,
) {
    let dt = time.delta_secs();
    let targets: Vec<(Entity, Vec3)> = players
        .iter()
        .chain(&bots)
        .filter_map(|e| hits.targets.get(e).ok().map(|t| (e, t.1.pos)))
        .collect();
    for (entity, mut zombie, status) in &mut zombies {
        zombie.cooldown -= dt;
        if status.frozen() {
            zombie.swing = None;
            continue;
        }
        let Ok(at) = hits.targets.get(entity).map(|t| t.1.pos) else {
            continue;
        };
        let k = kind(zombie.kind);
        let in_reach = |reach: f32| {
            targets
                .iter()
                .filter(|(_, pos)| pos.distance(at) < reach && (pos.y - at.y).abs() < 1.4)
                .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
                .copied()
        };
        // A leap landed: everyone under it is hit.
        if let Some(slam) = zombie.slam.take() {
            for &(target, pos) in &targets {
                if pos.distance(slam) < super::kinds::LEAP_RADIUS
                    && let Some(hurt) = hits.hurt(
                        entity,
                        target,
                        super::kinds::LEAP_DAMAGE,
                        false,
                        WeaponKind::Knife,
                    )
                {
                    hits.wounded(target, &hurt, pos - slam, pos, WeaponKind::Knife);
                    for _ in 0..bites_per(&zombie) {
                        bites.write(super::infection::Bite(target));
                    }
                }
            }
        }
        if zombie.leap.busy() {
            zombie.swing = None;
            continue;
        }
        // A bloater doesn't swing: it bursts (`kinds::bursts`).
        if zombie.kind == BLOATER {
            if in_reach(k.reach).is_some()
                && let Some(hurt) = hits.hurt(entity, entity, f32::MAX, false, WeaponKind::Grenade)
            {
                hits.wounded(entity, &hurt, Vec3::Y, at, WeaponKind::Grenade);
            }
            continue;
        }
        match zombie.swing {
            Some(t) => {
                let t = t + dt;
                if t - dt < SWING_LANDS
                    && t >= SWING_LANDS
                    && let Some((target, pos)) = in_reach(k.reach + 0.4)
                    && let Some(hurt) =
                        hits.hurt(entity, target, zombie.damage(), false, WeaponKind::Knife)
                {
                    hits.wounded(target, &hurt, pos - at, pos, WeaponKind::Knife);
                    for _ in 0..bites_per(&zombie) {
                        bites.write(super::infection::Bite(target));
                    }
                }
                zombie.swing = (t < SWING_SECS).then_some(t);
            }
            None if zombie.cooldown <= 0.0 && in_reach(k.reach).is_some() => {
                zombie.swing = Some(0.0);
                let health = hits.targets.get(entity).map_or(0.0, |t| t.0.0);
                zombie.cooldown = zombie.cooldown(health);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_zombie_steps_up_follows_ramps_down_and_falls_off_ledges() {
        let dt = 1.0 / 60.0;
        // A step up: straight onto it.
        assert_eq!(settle(0.9, Some(1.2), 0.0, dt), (1.2, 0.0));
        // A gentle slope down: it stays on it.
        assert_eq!(settle(0.9, Some(0.85), 0.0, dt), (0.85, 0.0));
        // Off a 3 m ledge: it falls, faster and faster, and lands.
        let (mut y, mut fall) = (3.9, 0.0);
        let mut steps = 0;
        while fall > 0.0 || y > 0.9 {
            (y, fall) = settle(y, Some(0.9), fall, dt);
            steps += 1;
            assert!(steps < 120, "never landed");
        }
        assert_eq!(y, 0.9);
        // About 0.45 s for 3 m under the players' gravity.
        assert!((20..40).contains(&steps), "{steps}");
    }

    use rand::{SeedableRng, rngs::StdRng};

    use super::*;

    fn calm() -> Zombie {
        Zombie {
            kind: WALKER,
            crack: 0,
            mind: Mind::Advance,
            quiet: 0.0,
            stuck_at: Vec3::ZERO,
            stuck_for: 0.0,
            detour: 0.0,
            heading: Vec3::ZERO,
            lane: 0.0,
            sway: (0.0, 1.0),
            speed: 1.0,
            yaw: 0.0,
            cooldown: 0.0,
            swing: None,
            shove: Vec2::ZERO,
            leap: default(),
            leap_wait: 0.5,
            slam: None,
            stagger: 0.0,
            fall: 0.0,
            limbs: None,
            lost: 0,
            scale: 1.0,
            wave: 1,
            variant: 0,
            perks: 0,
            max_health: 100.0,
            unhit: 0.0,
        }
    }

    #[test]
    fn a_noise_draws_a_calm_zombie_but_not_a_hunting_one() {
        let at = Vec3::new(0.0, 0.9, 0.0);
        let mut z = calm();
        z.hear(Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(z.mind.name(), "investigate");
        // Spotting someone beats any noise, and a noise doesn't undo it.
        let prey = Entity::from_raw_u32(7).unwrap();
        let them = Vec3::new(5.0, 0.9, 5.0);
        assert!(z.think(at, Some((prey, them)), |_| Some(them), 0.1));
        z.hear(Vec3::new(-10.0, 0.0, 0.0));
        assert_eq!(z.mind.name(), "hunt");
        // Seeing them again isn't spotting them again.
        assert!(!z.think(at, Some((prey, them)), |_| Some(them), 0.1));
    }

    #[test]
    fn a_hunter_that_loses_sight_goes_where_it_last_saw_them() {
        let at = Vec3::new(0.0, 0.9, 0.0);
        let mut z = calm();
        let prey = Entity::from_raw_u32(7).unwrap();
        let them = Vec3::new(5.0, 0.9, 5.0);
        z.think(at, Some((prey, them)), |_| Some(them), 0.1);
        let mut t = 0.0;
        while z.mind.hunting() {
            z.think(at, None, |_| Some(Vec3::new(30.0, 0.9, 0.0)), 0.1);
            t += 0.1;
            assert!(t < SURVIVAL_LOSE_SECS + 1.0, "still hunting");
        }
        assert!(t > SURVIVAL_LOSE_SECS - 0.2, "{t}");
        let Mind::Investigate { spot, .. } = z.mind else {
            panic!("{}", z.mind.name());
        };
        assert!(spot.distance(Vec3::new(5.0, 0.0, 5.0)) < 1e-4, "{spot}");
        // There, it looks round, then heads for the keep again.
        for _ in 0..((SURVIVAL_LOOK_SECS / 0.1) as usize + 2) {
            z.think(Vec3::new(5.0, 0.9, 5.0), None, |_| None, 0.1);
        }
        assert_eq!(z.mind.name(), "advance");
    }

    #[test]
    fn a_quiet_zombie_drifts_toward_players() {
        let mut z = calm();
        let at = Vec3::new(0.0, 0.9, 30.0);
        for _ in 0..((SURVIVAL_QUIET_SECS / 0.1) as usize + 2) {
            z.think(at, None, |_| None, 0.1);
        }
        assert_eq!(z.mind.name(), "drift");
    }

    #[test]
    fn early_waves_are_walkers() {
        let mut rng = StdRng::seed_from_u64(3);
        for _ in 0..200 {
            assert_eq!(pick_kind(1, &mut rng), WALKER);
            assert_ne!(pick_kind(7, &mut rng), BRUTE);
        }
        let late: Vec<u8> = (0..500).map(|_| pick_kind(12, &mut rng)).collect();
        assert!(late.contains(&BRUTE) && late.contains(&RUNNER));
    }

    #[test]
    fn kinds_join_the_mix_wave_by_wave() {
        let mut rng = StdRng::seed_from_u64(9);
        let seen = |n: u16, rng: &mut StdRng| -> Vec<u8> {
            (0..2000).map(|_| pick_kind(n, rng)).collect()
        };
        let w2 = seen(2, &mut rng);
        assert!(w2.iter().all(|&k| k == WALKER));
        let w4 = seen(4, &mut rng);
        assert!(w4.contains(&CRAWLER) && w4.contains(&BLOATER) && !w4.contains(&LEAPER));
        let w8 = seen(8, &mut rng);
        assert!(w8.contains(&LEAPER) && !w8.contains(&BRUTE));
    }

    #[test]
    fn a_wave_is_its_size_and_its_kinds_are_spread_out() {
        let mut rng = StdRng::seed_from_u64(4);
        for n in [3, 6, 12, 30] {
            for _ in 0..200 {
                let size = 9 + 6 * (n as usize - 1);
                let queue = fill_wave(n, size, crate::survival::protocol::NORMAL, &mut rng);
                assert_eq!(queue.len(), size);
                // No more pairs than there are too many of one kind for,
                // and three in a row only where pairs can't go round.
                let pairs = queue.windows(2).filter(|w| w[0] == w[1]).count();
                assert!(pairs <= fewest_pairs(&queue) + 1, "wave {n}: {queue:?}");
                let most = most_of_a_kind(&queue);
                if most <= 2 * (queue.len() - most + 1) {
                    let threes = queue.windows(3).filter(|w| w[0] == w[1] && w[1] == w[2]);
                    assert_eq!(threes.count(), 0, "wave {n}: {queue:?}");
                }
            }
        }
    }

    #[test]
    fn special_waves_have_their_own_mix() {
        let mut rng = StdRng::seed_from_u64(6);
        let rush = fill_wave(8, 40, RUSH, &mut rng);
        assert_eq!(rush.len(), 40);
        assert!(rush.iter().all(|&k| k == RUNNER));
        let brutes = fill_wave(13, 90, BRUTES, &mut rng);
        assert!(brutes.iter().all(|&k| k == BRUTE || k == WALKER));
        let share = brutes.iter().filter(|&&k| k == BRUTE).count() as f32 / 90.0;
        assert!((0.2..0.45).contains(&share), "{share}");
    }

    #[test]
    fn frenzy_swings_faster_when_hurt() {
        let mut z = calm();
        let k = kind(WALKER).cooldown;
        assert_eq!(z.cooldown(40.0), k);
        z.perks = perks::bit(FRENZY);
        assert_eq!(z.cooldown(60.0), k);
        assert!(z.cooldown(40.0) < k * 0.7);
    }

    #[test]
    fn cracks_change_from_one_zombie_to_the_next() {
        let mut rng = StdRng::seed_from_u64(5);
        let open = [(0, 1.0), (1, 1.0), (2, 1.0)];
        for _ in 0..200 {
            let c = pick_crack(&open, &[Some(1), Some(2)], &mut rng);
            assert_eq!(c, 0);
        }
        // With only one open, that one.
        assert_eq!(pick_crack(&[(3, 1.0)], &[Some(3)], &mut rng), 3);
    }

    #[test]
    fn waves_make_zombies_tougher_and_faster_up_to_a_point() {
        let (h1, s1) = scaled(kind(WALKER), 1);
        let (h10, s10) = scaled(kind(WALKER), 10);
        let (_, s50) = scaled(kind(WALKER), 50);
        assert_eq!(h1, 80.0 * SURVIVAL_HORDE_HEALTH);
        // 4% a wave: about 42% more by wave 10.
        assert!((h10 / h1 - 1.42).abs() < 0.01, "{h10}");
        assert!(s10 > s1);
        assert!((s50 / s1 - 1.33).abs() < 0.01);
    }

    #[test]
    fn crowds_push_apart() {
        let near = |kind| [(Vec3::ZERO, WALKER), (Vec3::new(0.5, 0.0, 0.0), kind)];
        let push = keep_apart(&near(RUNNER), Vec3::ZERO, WALKER);
        assert!(push.x < 0.0);
        // Its own kind it keeps further from.
        let own = keep_apart(&near(WALKER), Vec3::ZERO, WALKER);
        assert!(own.x < push.x, "{own} {push}");
        let between = [(Vec3::new(1.0, 0.0, 0.0), WALKER)];
        assert!(keep_apart(&between, Vec3::ZERO, WALKER).x < 0.0);
        assert_eq!(keep_apart(&between, Vec3::ZERO, RUNNER), Vec2::ZERO);
        assert_eq!(
            keep_apart(&[(Vec3::new(5.0, 0.0, 0.0), WALKER)], Vec3::ZERO, WALKER),
            Vec2::ZERO
        );
        // One on a ramp above another doesn't push it.
        assert_eq!(
            keep_apart(&[(Vec3::new(0.5, 2.0, 0.0), WALKER)], Vec3::ZERO, WALKER),
            Vec2::ZERO
        );
    }
}

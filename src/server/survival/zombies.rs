//! Zombies: how they come through the cracks, find their way to the keep
//! and to players, and hit them.
//!
//! There is no navigation mesh. Each crack has a fixed route to a keep door
//! (`survival/cracks.rs`); along it a zombie steers with three short "whisker"
//! rays against the world, keeps clear of other zombies, and follows the
//! ground with a ray down (so it climbs ramps and steps, and falls, under
//! the players' gravity, off anything higher). A player it can see within
//! [`SIGHT`] meters, or any player once it reaches the keep, it chases.
//! The server writes each zombie's `Pose`, which every machine draws.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_replicon::prelude::*;
use rand::Rng;

use super::status::Status;
use crate::{
    config::{
        GRAVITY, SURVIVAL_ARMLESS_DAMAGE, SURVIVAL_MAX_ALIVE, SURVIVAL_ONE_ARM_DAMAGE,
        SURVIVAL_SPAWN_SECS, SURVIVAL_ZOMBIE_STEP,
    },
    net::{Dead, Health, Mob, Out, Player, PlayerName, Pose, to_all},
    physics::Layer,
    server::{
        combat::Hits,
        players::{OwnHitbox, PlayerClient, hitbox, hitbox_shape},
    },
    survival::{
        cracks::{CRACKS, climb, entry, route_len, way_to, waypoint},
        protocol::{BLOATER, BRUTE, CRAWLER, Fallen, Flash, LEAPER, RUNNER, WALKER},
    },
    weapon::WeaponKind,
};

/// How far a zombie sees a player (when the walls don't hide them).
const SIGHT: f32 = 18.0;
/// Close enough to the next route point to head for the one after.
const ARRIVE: f32 = 1.4;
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
    // Low and quick, in packs (`fill_wave`).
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
/// Crawlers come this many at a time.
const PACK: usize = 4;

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

/// Wave `n`'s zombies, last to come first: `size` of them, crawlers in
/// packs that come through together.
pub fn fill_wave(n: u16, size: usize, rng: &mut impl Rng) -> Vec<u8> {
    let mut queue = Vec::with_capacity(size);
    while queue.len() < size {
        let id = pick_kind(n, rng);
        let count = if id == CRAWLER { PACK } else { 1 };
        for _ in 0..count.min(size - queue.len()) {
            queue.push(id);
        }
    }
    queue
}

/// Health grows 8% a wave, speed 2% a wave (up to a third more).
pub fn scaled(k: &Kind, wave: u16) -> (f32, f32) {
    let w = wave.saturating_sub(1) as f32;
    (
        k.health * 1.08f32.powf(w),
        k.speed * (1.0 + 0.02 * w).min(1.33),
    )
}

/// Server-only: a zombie's mind.
#[derive(Component)]
pub struct Zombie {
    pub kind: u8,
    pub crack: usize,
    /// The next point on its crack's route (past the end: chase anyone).
    pub next: usize,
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
}

impl Zombie {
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

/// The body of one of a kind's people (`survival::looks::variant`), for
/// kinds that are people standing up.
fn person(id: u8, variant: u8) -> Option<crate::avatar::physique::Physique> {
    matches!(id, WALKER | RUNNER | BRUTE)
        .then(|| crate::survival::looks::variant(id, variant).physique)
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

/// A body lying along the ground, head first: a crawler's, or a zombie's
/// that lost a leg. Shoot low.
pub fn crawling_hitbox() -> Collider {
    Collider::compound(vec![(
        Vec3::new(0.0, -0.62, -0.15),
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        Collider::capsule(0.28, 0.8),
    )])
}

/// Server-only: zombies waiting to come through the cracks this wave.
#[derive(Resource, Default)]
pub struct Spawner {
    pub queue: Vec<u8>,
    pub wave: u16,
    pub timer: f32,
    /// Open cracks, and how often each is chosen (the Barricade perk lowers
    /// the one nearest whoever has it).
    pub weights: Vec<(usize, f32)>,
    /// The crack a pack of crawlers is coming through.
    pub pack: Option<usize>,
}

/// Bring the next queued zombie through a crack, when there's room.
pub fn spawn(
    time: Res<Time>,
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
    spawner.timer = SURVIVAL_SPAWN_SECS;
    let mut rng = rand::rng();
    let total: f32 = spawner.weights.iter().map(|w| w.1).sum();
    let mut roll = rng.random::<f32>() * total;
    let crack = spawner
        .weights
        .iter()
        .find(|w| {
            roll -= w.1;
            roll <= 0.0
        })
        .map_or(spawner.weights[0].0, |w| w.0);
    let Some(id) = spawner.queue.pop() else {
        return;
    };
    // A pack comes through one crack, close together.
    let crack = if id == CRAWLER {
        *spawner.pack.get_or_insert(crack)
    } else {
        crack
    };
    if id == CRAWLER && spawner.queue.last() == Some(&CRAWLER) {
        spawner.timer = 0.3;
    } else {
        spawner.pack = None;
    }
    let pos = entry(crack);
    let hole = CRACKS[crack].at;
    flash.write(to_all(Flash::Dust {
        at: Vec3::new(hole.x, 0.9, hole.y),
    }));
    let inward = CRACKS[crack].inward;
    let yaw = (-inward.x).atan2(-inward.y);
    let body = rand::rng().random();
    spawn_zombie(&mut commands, id, spawner.wave, crack, 0, pos, yaw, body);
}

/// A zombie of kind `id`, as tough as wave `wave` makes it, at `pos`,
/// following crack `crack`'s route from point `next` (past the end: it goes
/// for whoever is nearest), with body `variant` of its kind's
/// (`survival::looks::variant`).
#[allow(clippy::too_many_arguments)]
pub fn spawn_zombie(
    commands: &mut Commands,
    id: u8,
    wave: u16,
    crack: usize,
    next: usize,
    pos: Vec3,
    yaw: f32,
    variant: u8,
) {
    let mut zombie = commands.spawn(zombie(id, wave, crack, next, pos, yaw, variant));
    match id {
        // People of every height: hit as tall as they are, the head where
        // this one's is.
        WALKER | RUNNER | BRUTE => {
            if let Some(body) = person(id, variant) {
                zombie.insert((
                    standing_hitbox(body.height),
                    OwnHitbox {
                        head_line: body.head_line(),
                    },
                ));
            }
        }
        // Always crouched, ready to spring (1.1 m): hit as a crouching
        // player is.
        LEAPER => {
            zombie.insert((hitbox_shape(true), OwnHitbox { head_line: 0.12 }));
        }
        // A belly 1.5 m across on squat legs, 1.3 m tall, its little head on
        // top from 1.2 m.
        BLOATER => {
            zombie.insert((
                Collider::compound(vec![(
                    Vec3::new(0.0, -0.3, 0.0),
                    Quat::IDENTITY,
                    Collider::sphere(0.72),
                )]),
                OwnHitbox { head_line: 0.3 },
            ));
        }
        _ => {}
    }
    if id == CRAWLER {
        zombie.insert(crawling_hitbox());
    }
}

fn zombie(
    id: u8,
    wave: u16,
    crack: usize,
    next: usize,
    pos: Vec3,
    yaw: f32,
    variant: u8,
) -> impl Bundle {
    let k = kind(id);
    let (health, speed) = scaled(k, wave);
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
            next,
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
            scale: person(id, variant).map_or(1.0, |p| p.scale()),
        },
        Status::default(),
    )
}

/// A player a zombie could go for.
struct Prey {
    pos: Vec3,
}

/// Walk every zombie: toward a player it sees, else along its route.
#[allow(clippy::type_complexity)]
pub fn steer(
    time: Res<Time>,
    spatial: SpatialQuery,
    mut zombies: Query<(&mut Zombie, &mut Pose, &Status), Without<Dead>>,
    players: Query<&Pose, (With<Player>, Without<Zombie>, Without<Fallen>, Without<Out>)>,
) {
    let dt = time.delta_secs();
    let prey: Vec<Prey> = players.iter().map(|pose| Prey { pos: pose.pos }).collect();
    let crowd: Vec<Vec3> = zombies.iter().map(|z| z.1.pos).collect();
    let walls = SpatialQueryFilter::from_mask(Layer::World);
    let mut rng = rand::rng();

    for (mut zombie, mut pose, status) in &mut zombies {
        // A leaper mid-leap is moved by `kinds::leap`.
        if zombie.leap.busy() {
            continue;
        }
        let at = pose.pos;
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        // Someone to chase: in sight, or anyone once inside the keep.
        let arrived = zombie.next >= route_len(zombie.crack);
        let point = (!arrived).then(|| waypoint(zombie.crack, zombie.next));
        let seen = prey
            .iter()
            .filter(|p| {
                let d = p.pos.distance(at);
                arrived || (d < SIGHT && can_see(&spatial, &walls, at, p.pos))
            })
            .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
        // Up on a platform or the roof: by the ramp that leads there.
        let climbing = seen.and_then(|p| climb(at, p.pos));
        let goal = match seen {
            _ if let Some(climbing) = climbing => climbing,
            // In sight: straight for them. Otherwise by a door if the keep's
            // wall is between.
            Some(p) if !arrived || can_see(&spatial, &walls, at, p.pos) => flat(p.pos),
            Some(p) => way_to(flat(at), flat(p.pos)),
            None if let Some(point) = point => point,
            // Nobody left standing: mill about in the keep.
            None => Vec2::new(rng.random_range(-3.0..3.0), rng.random_range(-3.0..3.0)),
        };
        if let Some(point) = point
            && flat(at).distance(point) < ARRIVE
        {
            zombie.next += 1;
        }

        let reach = kind(zombie.kind).reach;
        // Within reach, and not above or below it (where `attack` won't swing).
        let close = seen.is_some_and(|p| {
            flat(p.pos).distance(flat(at)) < reach * 0.9 && (p.pos.y - at.y).abs() < 1.4
        });
        let mut speed = zombie.speed * status.speed_scale();
        if zombie.stagger > 0.0 {
            zombie.stagger -= dt;
            speed *= 0.25;
        }
        if close || zombie.swing.is_some() {
            speed = 0.0;
        }
        let mut dir = (goal - flat(at)).normalize_or_zero();
        if speed > 0.0 {
            dir = avoid_walls(&spatial, &walls, at, dir);
            dir = (dir + keep_apart(&crowd, at)).normalize_or_zero();
        }
        let step = dir * speed * dt + std::mem::take(&mut zombie.shove);
        let mut next = at + Vec3::new(step.x, 0.0, step.y);
        // Where it would stand there. Nowhere (inside something taller than a
        // step, or off the map): it stays where it is.
        let mut floor = ground(&spatial, &walls, next).or_else(|| {
            next = at;
            ground(&spatial, &walls, at)
        });
        // Going up a ramp, it doesn't step off the side: it waits for room.
        if climbing.is_some() && next != at && floor.is_none_or(|f| f < at.y - SURVIVAL_ZOMBIE_STEP)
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
        let face = if close {
            (goal - flat(at)).normalize_or_zero()
        } else {
            dir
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

/// Turn away from what's just ahead: three rays at knee height, straight
/// on and 35 degrees to each side. Take the clear side nearer the goal. A
/// slope gentle enough to walk up (a ramp) isn't in the way.
fn avoid_walls(spatial: &SpatialQuery, walls: &SpatialQueryFilter, at: Vec3, dir: Vec2) -> Vec2 {
    const LOOK: f32 = 1.3;
    let knee = at - Vec3::Y * 0.5;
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
/// the same height (not one on a ramp above another).
fn keep_apart(crowd: &[Vec3], at: Vec3) -> Vec2 {
    let mut push = Vec2::ZERO;
    for other in crowd.iter().filter(|o| (o.y - at.y).abs() < 1.2) {
        let d = Vec2::new(at.x - other.x, at.z - other.z);
        let len = d.length();
        if len > 0.01 && len < 0.9 {
            push += d / len * (0.9 - len) * 1.5;
        }
    }
    push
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
                }
                zombie.swing = (t < SWING_SECS).then_some(t);
            }
            None if zombie.cooldown <= 0.0 && in_reach(k.reach).is_some() => {
                zombie.swing = Some(0.0);
                zombie.cooldown = k.cooldown;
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
    fn a_wave_is_its_size_with_crawlers_in_packs() {
        let mut rng = StdRng::seed_from_u64(4);
        for n in [3, 6, 12, 30] {
            let size = 3 + 2 * (n as usize - 1);
            let queue = fill_wave(n, size, &mut rng);
            assert_eq!(queue.len(), size);
        }
        // Over many waves, crawlers come in runs of four (or fewer at the
        // end of a wave).
        let queue = fill_wave(20, 4000, &mut rng);
        let mut run = 0;
        for (i, &k) in queue.iter().enumerate() {
            if k == CRAWLER {
                run += 1;
            }
            let ends = queue.get(i + 1) != Some(&CRAWLER);
            if k == CRAWLER && ends {
                assert_eq!(run % PACK, 0, "a pack of {run} at {i}");
                run = 0;
            }
        }
    }

    #[test]
    fn waves_make_zombies_tougher_and_faster_up_to_a_point() {
        let (h1, s1) = scaled(kind(WALKER), 1);
        let (h10, s10) = scaled(kind(WALKER), 10);
        let (_, s50) = scaled(kind(WALKER), 50);
        assert_eq!(h1, 80.0);
        assert!(h10 > 150.0 && h10 < 170.0);
        assert!(s10 > s1);
        assert!((s50 / s1 - 1.33).abs() < 0.01);
    }

    #[test]
    fn crowds_push_apart() {
        let push = keep_apart(&[Vec3::ZERO, Vec3::new(0.5, 0.0, 0.0)], Vec3::ZERO);
        assert!(push.x < 0.0);
        assert_eq!(
            keep_apart(&[Vec3::new(5.0, 0.0, 0.0)], Vec3::ZERO),
            Vec2::ZERO
        );
        // One on a ramp above another doesn't push it.
        assert_eq!(
            keep_apart(&[Vec3::new(0.5, 2.0, 0.0)], Vec3::ZERO),
            Vec2::ZERO
        );
    }
}

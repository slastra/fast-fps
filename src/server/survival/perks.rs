//! Zombie perks on the server: which join the run and when, which zombie
//! gets which, and the perks that act on their own (Regrowth healing, Rise
//! Again getting up, Volatile bursting). The rest are read where they act:
//! Keen Ears in `hearing.rs`, Frenzy and Virulent in `zombies::attack`,
//! Armored in `effects::on_hit` and `zombies::steer`, Thick Skull as the
//! core's `Armor` (`server/combat.rs`). What each does is in
//! `survival/perks.rs`.
//!
//! A run draws its order of perks at the start, shuffled within each tier,
//! easy first. Every `SURVIVAL_PERK_EVERY` waves the next joins the pool
//! (`Survival::perks`), and about half that wave has it. Any zombie may
//! also roll perks from the pool, more likely as the waves go on.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use rand::{Rng, seq::SliceRandom};

use super::{
    kinds::{Cloud, release},
    status::Status,
    zombies::{Born, Mind, Zombie, spawn_zombie},
};
use crate::{
    config::{
        PERK_REGROWTH, PERK_REGROWTH_AFTER, PERK_RISE_SECS, PERK_VOLATILE_RADIUS,
        PERK_VOLATILE_SECS, PERK_VOLATILE_TICK, SURVIVAL_MAX_PERKS, SURVIVAL_PERK_CHANCE,
        SURVIVAL_PERK_EVERY, SURVIVAL_PERK_MOST,
    },
    debug::probe::Probe,
    net::{Dead, Health, Pose, to_all},
    server::{combat::HitLanded, rules::Died},
    survival::{
        perks::{self, PERKS, REGROWTH, RISE_AGAIN, Tier, VOLATILE, bit, elite},
        protocol::{Flash, Survival},
    },
};

/// Server-only: the order perks join this run, by `survival::perks` id.
#[derive(Resource, Clone, Debug)]
pub struct PerkPlan(pub Vec<u8>);

impl Default for PerkPlan {
    fn default() -> Self {
        Self::draw(&mut rand::rng())
    }
}

impl PerkPlan {
    /// A new order: the easy perks first, then the middle, then the hard,
    /// each tier shuffled.
    pub fn draw(rng: &mut impl Rng) -> Self {
        let mut order = Vec::with_capacity(PERKS.len());
        for tier in [Tier::Easy, Tier::Middle, Tier::Hard] {
            let mut these: Vec<u8> = (0..PERKS.len() as u8)
                .filter(|&p| PERKS[p as usize].tier == tier)
                .collect();
            these.shuffle(rng);
            order.extend(these);
        }
        Self(order)
    }

    /// The perks in the pool during wave `wave`.
    pub fn pool(&self, wave: u16) -> u8 {
        let n = (wave / SURVIVAL_PERK_EVERY) as usize;
        self.0.iter().take(n).fold(0, |set, &p| set | bit(p))
    }

    /// The perk that joins the pool at wave `wave`, if one does.
    pub fn fresh(&self, wave: u16) -> Option<u8> {
        if wave == 0 || !wave.is_multiple_of(SURVIVAL_PERK_EVERY) {
            return None;
        }
        self.0
            .get((wave / SURVIVAL_PERK_EVERY) as usize - 1)
            .copied()
    }
}

/// A zombie's chance of its first perk in wave `wave`.
pub fn chance(wave: u16) -> f32 {
    (SURVIVAL_PERK_CHANCE * f32::from(wave.saturating_sub(3))).min(SURVIVAL_PERK_MOST)
}

/// The perks a zombie of wave `wave` comes with: the `fresh` perk half the
/// time, then from the `pool` at [`chance`], each more at half the chance
/// of the last, up to `SURVIVAL_MAX_PERKS`.
pub fn roll(pool: u8, wave: u16, fresh: Option<u8>, rng: &mut impl Rng) -> u8 {
    let mut set = 0u8;
    if let Some(p) = fresh
        && rng.random_bool(0.5)
    {
        set |= bit(p);
    }
    let mut p = chance(wave);
    while set.count_ones() < SURVIVAL_MAX_PERKS && rng.random::<f32>() < p {
        let left: Vec<u8> = (0..8).filter(|&i| pool & !set & bit(i) != 0).collect();
        let Some(&pick) = left.get(rng.random_range(0..left.len().max(1))) else {
            break;
        };
        set |= bit(pick);
        p *= 0.5;
    }
    set
}

/// Server-only: Rise Again zombies that are down, and how long until each
/// gets up. They count among the wave's zombies left.
#[derive(Resource, Default)]
pub struct Risers(pub Vec<(Born, f32)>);

/// A zombie that dies: Rise Again gets up later, unless it was killed by a
/// shot to the head or it was burning; Volatile bursts into gas.
#[allow(clippy::type_complexity)]
pub fn deaths(
    mut died: MessageReader<Died>,
    mut hits: MessageReader<HitLanded>,
    zombies: Query<(&Zombie, &Pose, &Status)>,
    mut risers: ResMut<Risers>,
    mut flash: MessageWriter<ToClients<Flash>>,
    mut commands: Commands,
) {
    let headshots: Vec<Entity> = hits
        .read()
        .filter(|h| h.killed && h.head)
        .map(|h| h.target)
        .collect();
    for d in died.read() {
        let Ok((zombie, pose, status)) = zombies.get(d.victim) else {
            continue;
        };
        let head = headshots.contains(&d.victim);
        if zombie.has(RISE_AGAIN) && !head && !status.burning() {
            let born = Born {
                // Up again, and after whoever is nearest.
                mind: Mind::Drift,
                yaw: zombie.yaw,
                variant: zombie.variant,
                perks: zombie.perks & !bit(RISE_AGAIN),
                ..Born::new(zombie.kind, zombie.wave, zombie.crack, pose.pos)
            };
            risers.0.push((born, PERK_RISE_SECS));
        }
        if zombie.has(VOLATILE) {
            let cloud = Cloud {
                at: pose.pos,
                radius: PERK_VOLATILE_RADIUS,
                secs: PERK_VOLATILE_SECS,
                damage: PERK_VOLATILE_TICK,
            };
            release(&mut commands, &mut flash, cloud, d.victim, d.killer);
        }
    }
}

/// Rise Again zombies get up when their time comes.
pub fn rise(
    time: Res<Time>,
    mut risers: ResMut<Risers>,
    mut flash: MessageWriter<ToClients<Flash>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    risers.0.retain_mut(|(born, left)| {
        *left -= dt;
        if *left > 0.0 {
            return true;
        }
        flash.write(to_all(Flash::Dust { at: born.pos }));
        spawn_zombie(&mut commands, *born);
        false
    });
}

/// Regrowth: a zombie left alone a while heals, unless it's burning.
pub fn regrow(time: Res<Time>, mut zombies: Query<(&Zombie, &Status, &mut Health), Without<Dead>>) {
    let dt = time.delta_secs();
    for (zombie, status, mut health) in &mut zombies {
        if !zombie.has(REGROWTH)
            || zombie.unhit < PERK_REGROWTH_AFTER
            || status.burning()
            || health.0 >= zombie.max_health
        {
            continue;
        }
        health.0 = (health.0 + zombie.max_health * PERK_REGROWTH * dt).min(zombie.max_health);
    }
}

/// For test scripts: the run's pool, how many zombies up have each perk,
/// the elites, and the risers waiting; and for the most hurt zombie up,
/// what it has lost and whether it's staggering.
pub fn publish(
    probe: Option<ResMut<Probe>>,
    runs: Query<&Survival>,
    zombies: Query<(&Zombie, &Health), Without<Dead>>,
    risers: Res<Risers>,
) {
    let Some(mut probe) = probe else {
        return;
    };
    let run = runs.single().ok();
    let pool = run.map_or(0, |r| r.perks);
    probe.set("perk_pool", pool.count_ones());
    let names: Vec<String> = (0..PERKS.len() as u8)
        .filter(|&p| perks::has(pool, p))
        .map(perks::key)
        .collect();
    probe.set(
        "perk_names",
        if names.is_empty() {
            "none".into()
        } else {
            names.join(",")
        },
    );
    for p in 0..PERKS.len() as u8 {
        let n = zombies.iter().filter(|z| z.0.has(p)).count();
        probe.set(&format!("perk_{}", perks::key(p)), n);
    }
    probe.set(
        "elites",
        zombies.iter().filter(|z| elite(z.0.perks)).count(),
    );
    probe.set("risers", risers.0.len());
    probe.set("special", run.map_or(0, |r| r.special));
    probe.set("zombies_up", zombies.iter().count());
    let hurt = zombies
        .iter()
        .max_by(|a, b| (a.0.max_health - a.1.0).total_cmp(&(b.0.max_health - b.1.0)));
    probe.set(
        "zombie_hurt",
        format!("{:.1}", hurt.map_or(0.0, |z| z.0.max_health - z.1.0)),
    );
    probe.set(
        "zombie_stagger",
        u8::from(hurt.is_some_and(|z| z.0.stagger > 0.0)),
    );
}

#[cfg(test)]
mod tests {
    use rand::{SeedableRng, rngs::StdRng};

    use super::*;
    use crate::survival::perks::{FRENZY, KEEN_EARS, THICK_SKULL};

    #[test]
    fn perks_join_easy_first_one_every_five_waves() {
        let mut rng = StdRng::seed_from_u64(1);
        for _ in 0..50 {
            let plan = PerkPlan::draw(&mut rng);
            let tiers: Vec<Tier> = plan.0.iter().map(|&p| PERKS[p as usize].tier).collect();
            assert_eq!(tiers.len(), 8);
            assert!(tiers[..3].iter().all(|t| *t == Tier::Easy), "{tiers:?}");
            assert!(tiers[3..6].iter().all(|t| *t == Tier::Middle), "{tiers:?}");
            assert!(tiers[6..].iter().all(|t| *t == Tier::Hard), "{tiers:?}");
            assert_eq!(plan.pool(4), 0);
            assert_eq!(plan.pool(5), bit(plan.0[0]));
            assert_eq!(plan.pool(12).count_ones(), 2);
            assert_eq!(plan.pool(99).count_ones(), 8);
            assert_eq!(plan.fresh(5), Some(plan.0[0]));
            assert_eq!(plan.fresh(10), Some(plan.0[1]));
            assert_eq!(plan.fresh(11), None);
            assert_eq!(plan.fresh(0), None);
            assert_eq!(plan.fresh(45), None);
        }
    }

    #[test]
    fn perks_grow_likelier_with_the_waves() {
        assert_eq!(chance(3), 0.0);
        assert!((chance(13) - 0.3).abs() < 1e-5);
        assert_eq!(chance(40), SURVIVAL_PERK_MOST);
        let mut rng = StdRng::seed_from_u64(2);
        let pool = bit(KEEN_EARS) | bit(FRENZY) | bit(THICK_SKULL);
        let rate = |wave: u16, rng: &mut StdRng| {
            (0..4000)
                .filter(|_| roll(pool, wave, None, rng) != 0)
                .count() as f32
                / 4000.0
        };
        assert_eq!(rate(3, &mut rng), 0.0);
        let mid = rate(13, &mut rng);
        assert!((mid - 0.3).abs() < 0.04, "{mid}");
        // Only from the pool, never more than three, elites rarer.
        let rolls: Vec<u8> = (0..4000).map(|_| roll(pool, 40, None, &mut rng)).collect();
        assert!(rolls.iter().all(|r| r & !pool == 0 && r.count_ones() <= 3));
        let elites = rolls.iter().filter(|r| elite(**r)).count() as f32 / 4000.0;
        // Two perks or more: 0.6 x 0.3 of them.
        assert!((0.14..0.22).contains(&elites), "{elites}");
    }

    #[test]
    fn half_the_wave_has_the_new_perk() {
        let mut rng = StdRng::seed_from_u64(3);
        let have = (0..4000)
            .filter(|_| perks::has(roll(0, 5, Some(FRENZY), &mut rng), FRENZY))
            .count() as f32
            / 4000.0;
        assert!((have - 0.5).abs() < 0.04, "{have}");
    }
}

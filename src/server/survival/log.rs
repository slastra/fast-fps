//! Survival's part of the game's log (`server/log.rs`), read off the run as
//! it goes rather than written by each system: a run beginning and ending,
//! each wave (what it sent, a special wave, a zombie perk joining, how long
//! it took, who killed what, limbs shot off), players going down (and to
//! what), being revived, bleeding out and running out of ammo, and the
//! cards they take.

use std::collections::HashMap;

use bevy::prelude::*;

use super::zombies::{Spawner, Zombie, kind};
use crate::{
    net::{Kit, Mob, Out, Player, PlayerName},
    server::{
        combat::HitLanded,
        log::{GameLog, who},
        players::Joined,
        rules::Died,
    },
    survival::{
        cards::CARDS,
        perks::PERKS,
        protocol::{Bitten, Fallen, Phase, Survival, Upgrades, special_name},
    },
    weapon::{Class, WeaponKind},
};

/// Every gun the player owns is empty (knives and grenades don't count).
fn dry(kit: &Kit) -> bool {
    let guns: Vec<WeaponKind> = WeaponKind::ALL
        .into_iter()
        .filter(|w| kit.owns(*w) && w.def().class == Class::Gun)
        .collect();
    !guns.is_empty() && guns.iter().all(|w| kit.ammo[w.index()] == 0)
}

/// Where a player stands, as far as the log cares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Up,
    Down,
    Out,
}

/// What the log has seen so far.
#[derive(Default)]
pub struct Tally {
    phase: Option<(Phase, u16)>,
    run_began: f32,
    wave_began: f32,
    /// This wave's kills by player: all of them, and headshots.
    kills: HashMap<Entity, (u32, u32)>,
    limbs: u32,
    downs: u32,
    revives: u32,
    bled: u32,
    /// The kind of zombie that last downed each player.
    downed_by: HashMap<Entity, &'static str>,
    states: HashMap<Entity, State>,
    cards: HashMap<Entity, usize>,
    lost: HashMap<Entity, u8>,
    /// Players out of ammo, already logged.
    dry: HashMap<Entity, bool>,
    /// The perks in the run's pool at the last wave.
    perks: u8,
}

/// `n` things, `1 crack` or `2 cracks`.
fn count(n: impl Into<u64>, thing: &str) -> String {
    let n = n.into();
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

/// Mm:ss.
fn span(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[allow(clippy::too_many_arguments)]
pub fn watch(
    time: Res<Time>,
    runs: Query<&Survival>,
    spawner: Res<Spawner>,
    players: Query<
        (
            Entity,
            Option<&PlayerName>,
            Option<&Joined>,
            Has<Fallen>,
            Has<Out>,
            Option<&Upgrades>,
            Option<&Bitten>,
            Option<&Kit>,
        ),
        With<Player>,
    >,
    mobs: Query<(Entity, &Mob), With<Zombie>>,
    mut hits: MessageReader<HitLanded>,
    mut deaths: MessageReader<Died>,
    mut tally: Local<Tally>,
    mut log: MessageWriter<GameLog>,
) {
    let Ok(run) = runs.single() else {
        return;
    };
    let now = time.elapsed_secs();
    let t = &mut *tally;
    let name = |e: Entity| {
        players
            .get(e)
            .map_or_else(|_| "?".to_string(), |p| who(p.1, p.2))
    };

    // Kills, and what downed whom.
    for h in hits.read() {
        if h.killed && h.head && mobs.contains(h.target) {
            t.kills.entry(h.attacker).or_default().1 += 1;
        }
    }
    for d in deaths.read() {
        if mobs.contains(d.victim) {
            t.kills.entry(d.killer).or_default().0 += 1;
        } else if let Ok((_, mob)) = mobs.get(d.killer) {
            t.downed_by.insert(d.victim, kind(mob.kind).name);
        }
    }
    // Limbs shot off.
    for (entity, mob) in &mobs {
        let before = t.lost.insert(entity, mob.lost).unwrap_or(0);
        t.limbs += (mob.lost & !before).count_ones();
    }

    // Players going down, getting up, bleeding out; cards taken.
    for (entity, pname, joined, fallen, out, upgrades, bitten, kit) in &players {
        let empty = kit.is_some_and(dry);
        let was = t.dry.insert(entity, empty).unwrap_or(false);
        if empty && !was && run.phase == Phase::Wave {
            log.write(GameLog(format!(
                "{} out of ammo in wave {}",
                who(pname, joined),
                run.wave
            )));
        }
        let state = if out {
            State::Out
        } else if fallen {
            State::Down
        } else {
            State::Up
        };
        let before = t.states.insert(entity, state).unwrap_or(State::Up);
        let who = who(pname, joined);
        match (before, state) {
            (State::Up, State::Down) => {
                t.downs += 1;
                let by = t.downed_by.remove(&entity).unwrap_or("something");
                let bites = bitten.map_or(0, |b| b.0);
                let sick = if bites > 0 {
                    format!(", {} in", count(bites, "bite"))
                } else {
                    String::new()
                };
                log.write(GameLog(format!(
                    "{who} down to a {} in wave {}{sick}",
                    by.to_lowercase(),
                    run.wave
                )));
            }
            (State::Down, State::Up) if run.phase == Phase::Wave => {
                t.revives += 1;
                log.write(GameLog(format!("{who} back up")));
            }
            (State::Down, State::Out) => {
                t.bled += 1;
                log.write(GameLog(format!("{who} bled out")));
            }
            _ => {}
        }
        let held = upgrades.map_or(0, |u| u.0.len());
        let had = t.cards.insert(entity, held).unwrap_or(0);
        if let Some(u) = upgrades
            && held > had
        {
            for &id in &u.0[had..] {
                let card = CARDS.get(id as usize).map_or("?", |c| c.name);
                log.write(GameLog(format!("{who} takes {card}")));
            }
        }
    }

    // The run and its waves.
    let phase = (run.phase, run.wave);
    let before = t.phase.replace(phase);
    if before == Some(phase) {
        return;
    }
    let here: Vec<_> = players.iter().filter(|p| !p.4).collect();
    match (before, run.phase) {
        (None, _) | (Some((Phase::Over, _)), _) => {
            t.run_began = now;
            t.perks = 0;
            let names: Vec<String> = here.iter().map(|p| who(p.1, p.2)).collect();
            log.write(GameLog(if names.is_empty() {
                "run begins, nobody here yet".to_string()
            } else {
                format!(
                    "run begins: {} ({})",
                    count(names.len() as u64, "player"),
                    names.join(", ")
                )
            }));
        }
        _ => {}
    }
    match run.phase {
        Phase::Wave => {
            t.wave_began = now;
            t.kills.clear();
            t.lost.clear();
            (t.limbs, t.downs, t.revives, t.bled) = (0, 0, 0, 0);
            let mut kinds: Vec<(&str, u32)> = Vec::new();
            for &id in &spawner.queue {
                let n = kind(id).name;
                match kinds.iter_mut().find(|k| k.0 == n) {
                    Some(k) => k.1 += 1,
                    None => kinds.push((n, 1)),
                }
            }
            let kinds: Vec<String> = kinds
                .iter()
                .map(|(n, c)| format!("{} {c}", n.to_lowercase()))
                .collect();
            let special = special_name(run.special)
                .map(|s| format!(", special: {}", s.to_lowercase()))
                .unwrap_or_default();
            log.write(GameLog(format!(
                "wave {}: {} ({}), {}, {} up{special}",
                run.wave,
                count(run.left, "zombie"),
                kinds.join(", "),
                count(run.cracks.count_ones(), "crack"),
                count(here.iter().filter(|p| !p.3).count() as u64, "player"),
            )));
            let joined = run.perks & !t.perks;
            for (i, perk) in PERKS.iter().enumerate() {
                if joined & (1 << i) != 0 {
                    log.write(GameLog(format!(
                        "zombie perk joins the run: {}",
                        perk.name.to_lowercase()
                    )));
                }
            }
            t.perks = run.perks;
        }
        Phase::Breather | Phase::Over if before.is_some_and(|b| b.0 == Phase::Wave) => {
            let mut kills: Vec<_> = t.kills.iter().collect();
            kills.sort_by_key(|k| std::cmp::Reverse(k.1.0));
            let kills: Vec<String> = kills
                .iter()
                .map(|(e, (k, h))| format!("{} {k} ({h} head)", name(**e)))
                .collect();
            let how = if run.phase == Phase::Over {
                "lost"
            } else {
                "cleared"
            };
            log.write(GameLog(format!(
                "wave {} {how} after {}: kills {}; limbs {}; downs {}, revives {}, bled out {}",
                before.map_or(0, |b| b.1),
                span(now - t.wave_began),
                if kills.is_empty() {
                    "none".to_string()
                } else {
                    kills.join(", ")
                },
                t.limbs,
                t.downs,
                t.revives,
                t.bled,
            )));
        }
        _ => {}
    }
    if run.phase == Phase::Over && before.is_some_and(|b| b.0 != Phase::Over) {
        log.write(GameLog(format!(
            "run over at wave {} after {}",
            run.wave,
            span(now - t.run_began)
        )));
    }
}

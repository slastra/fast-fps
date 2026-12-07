//! The draft: at each breather every player is offered three cards and
//! takes one (`PickCard`, keys 1-3); whoever hasn't chosen when the wave
//! starts gets the rarest of them. The breather also tops up ammo. What's
//! offered depends on how the player is doing ([`Situation`]): hurt, short
//! of ammo, alone or with teammates.

use bevy::prelude::*;
use bevy_replicon::prelude::*;

use super::{Vigor, infection::Infection, resupply};
use crate::{
    net::{Health, Kit, Player, WeaponMods},
    server::players::{PlayerClient, find_player},
    survival::{
        cards::{Build, CARDS, Effect, LEVELED, Situation, default_pick, offer},
        protocol::{Offer, PickCard, Upgrades},
    },
};

pub(super) fn plugin(app: &mut App) {
    app.add_message::<Breather>().add_message::<WaveBegun>();
}

/// Server-only: a breather began after wave `0`.
#[derive(Message, Clone, Copy)]
pub struct Breather(pub u16);

/// Server-only: a wave began.
#[derive(Message, Clone, Copy)]
pub struct WaveBegun;

/// Offer cards at a breather (and top up ammo); settle unpicked offers when
/// the wave begins.
pub fn offers(
    mut breathers: MessageReader<Breather>,
    mut waves: MessageReader<WaveBegun>,
    mut players: Query<(
        &Build,
        &mut Upgrades,
        &mut Offer,
        &mut Kit,
        &mut Health,
        &WeaponMods,
        &Vigor,
        Option<&Infection>,
    )>,
    people: Query<&Player, With<PlayerClient>>,
) {
    let mut rng = rand::rng();
    let team = people.iter().filter(|p| !p.is_bot()).count();
    for Breather(wave) in breathers.read() {
        for (build, _, mut offered, mut kit, health, mods, vigor, infection) in &mut players {
            resupply(&mut kit, mods, 1.0);
            let situation = Situation {
                players: team,
                hurt: health.0 < vigor.0 * 0.5,
                short: short(&kit, mods),
                bitten: infection.is_some_and(|i| i.ever),
            };
            offered.0 = offer(build, *wave, situation, &mut rng);
        }
    }
    if waves.read().count() > 0 {
        for (_, mut upgrades, mut offered, mut kit, mut health, mods, vigor, _) in &mut players {
            let Some(id) = default_pick(&offered.0) else {
                continue;
            };
            offered.0.clear();
            take(id, &mut upgrades, &mut kit, &mut health, mods, vigor);
        }
    }
}

/// Without a spare magazine, beyond the one in it, for some gun they own.
fn short(kit: &Kit, mods: &WeaponMods) -> bool {
    LEVELED.iter().any(|&w| {
        let left = kit.ammo[w.index()];
        kit.owns(w)
            && left != Kit::UNLIMITED
            && u32::from(left) < 2 * WeaponMods::mag_of(Some(mods), w)
    })
}

/// A player chose a card.
pub fn receive_picks(
    mut picks: MessageReader<FromClient<PickCard>>,
    clients: Query<(Entity, &PlayerClient)>,
    mut players: Query<(
        &mut Upgrades,
        &mut Offer,
        &mut Kit,
        &mut Health,
        &WeaponMods,
        &Vigor,
    )>,
) {
    for FromClient { client_id, message } in picks.read() {
        let Some(entity) = find_player(*client_id, &clients) else {
            continue;
        };
        let Ok((mut upgrades, mut offered, mut kit, mut health, mods, vigor)) =
            players.get_mut(entity)
        else {
            continue;
        };
        let Some(&id) = offered.0.get(message.0 as usize) else {
            continue;
        };
        offered.0.clear();
        take(id, &mut upgrades, &mut kit, &mut health, mods, vigor);
    }
}

/// Take card `id`: add it to the player's cards, or for a refill, refill.
pub fn take(
    id: u8,
    upgrades: &mut Upgrades,
    kit: &mut Kit,
    health: &mut Health,
    mods: &WeaponMods,
    vigor: &Vigor,
) {
    match CARDS[id as usize].effect {
        Effect::Supplies => resupply(kit, mods, 2.0),
        Effect::Patch => health.0 = health.0.max(vigor.0),
        // Everything else lives in the list; `equip_all` applies it.
        _ => upgrades.0.push(id),
    }
}

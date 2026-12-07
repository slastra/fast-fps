//! Ammo boxes and medkits: a killed zombie sometimes leaves one (more often
//! for a player with Scavenger, ammo less often as the waves go on; an
//! elite always leaves ammo), and walking over it takes it. A medkit also
//! cures bites (`infection.rs`).

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use rand::Rng;

use super::{Vigor, resupply, zombies::Zombie};
use crate::{
    config::{
        SURVIVAL_AMMO_DROP, SURVIVAL_AMMO_FADE, SURVIVAL_AMMO_FLOOR, SURVIVAL_MED_DROP,
        SURVIVAL_MEDKIT, SURVIVAL_PICKUP_RANGE, SURVIVAL_PICKUP_SECS, SURVIVAL_SCAVENGER_AMMO_DROP,
        SURVIVAL_SCAVENGER_MED_DROP,
    },
    net::{Health, Kit, Out, Player, Pose, WeaponMods},
    server::rules::Died,
    survival::{
        cards::{Build, Perk},
        perks::elite,
        protocol::{Bitten, Fallen, Pickup, PickupKind},
    },
};

/// Server-only: seconds until a pickup is gone.
#[derive(Component)]
pub struct Lifetime(f32);

/// How much of the usual ammo drops in wave `wave`: a little less each
/// wave, down to a floor.
pub fn ammo_share(wave: u16) -> f32 {
    (1.0 - SURVIVAL_AMMO_FADE * f32::from(wave)).max(SURVIVAL_AMMO_FLOOR)
}

/// What drops when a zombie from wave `wave` is killed by someone with
/// `build`.
pub fn roll(build: Option<&Build>, wave: u16, rng: &mut impl Rng) -> Option<PickupKind> {
    let scavenger = build.is_some_and(|b| b.has(Perk::Scavenger));
    let (ammo, med) = if scavenger {
        (SURVIVAL_SCAVENGER_AMMO_DROP, SURVIVAL_SCAVENGER_MED_DROP)
    } else {
        (SURVIVAL_AMMO_DROP, SURVIVAL_MED_DROP)
    };
    let ammo = ammo * ammo_share(wave);
    let r = rng.random::<f32>();
    if r < med {
        Some(PickupKind::Medkit)
    } else if r < med + ammo {
        Some(PickupKind::Ammo)
    } else {
        None
    }
}

/// A killed zombie may leave something where it fell.
pub fn drop(
    mut deaths: MessageReader<Died>,
    zombies: Query<(&Pose, &Zombie)>,
    killers: Query<&Build>,
    mut commands: Commands,
) {
    let mut rng = rand::rng();
    for died in deaths.read() {
        let Ok((pose, zombie)) = zombies.get(died.victim) else {
            continue;
        };
        let rolled = roll(killers.get(died.killer).ok(), zombie.wave, &mut rng);
        let Some(kind) = rolled.or(elite(zombie.perks).then_some(PickupKind::Ammo)) else {
            continue;
        };
        let pos = Vec3::new(pose.pos.x, pose.pos.y - 0.75, pose.pos.z);
        spawn_pickup(&mut commands, kind, pos);
    }
}

/// Something to pick up, lying at `pos`.
pub fn spawn_pickup(commands: &mut Commands, kind: PickupKind, pos: Vec3) {
    commands.spawn((
        Name::new("Pickup"),
        Replicated,
        Pickup { kind, pos },
        Transform::from_translation(pos),
        Lifetime(SURVIVAL_PICKUP_SECS),
    ));
}

/// Walk over a pickup to take it; it's gone after a while either way.
#[allow(clippy::type_complexity)]
pub fn collect(
    time: Res<Time>,
    mut pickups: Query<(Entity, &Pickup, &mut Lifetime)>,
    mut players: Query<
        (
            &Pose,
            &Build,
            &mut Kit,
            &WeaponMods,
            &mut Health,
            &Vigor,
            &mut Bitten,
        ),
        (With<Player>, Without<Fallen>, Without<Out>),
    >,
    mut commands: Commands,
) {
    for (entity, pickup, mut life) in &mut pickups {
        life.0 -= time.delta_secs();
        if life.0 <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let taker = players
            .iter_mut()
            .find(|p| p.0.pos.distance(pickup.pos + Vec3::Y * 0.9) < SURVIVAL_PICKUP_RANGE);
        let Some((_, build, mut kit, mods, mut health, vigor, mut bitten)) = taker else {
            continue;
        };
        match pickup.kind {
            PickupKind::Ammo => {
                let bandolier = build.has(Perk::Bandolier);
                resupply(&mut kit, mods, if bandolier { 1.5 } else { 1.0 });
            }
            PickupKind::Medkit => {
                if health.0 >= vigor.0 && bitten.0 == 0 {
                    // Full and clean: leave it for someone who needs it.
                    continue;
                }
                health.0 = (health.0 + SURVIVAL_MEDKIT).min(vigor.0);
                bitten.set_if_neq(Bitten(0));
            }
        }
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use rand::{SeedableRng, rngs::StdRng};

    use super::*;
    use crate::survival::cards::id_of;

    fn rate(build: Option<&Build>, kind: PickupKind) -> f32 {
        let mut rng = StdRng::seed_from_u64(11);
        let n = 20_000;
        (0..n)
            .filter(|_| roll(build, 0, &mut rng) == Some(kind))
            .count() as f32
            / n as f32
    }

    #[test]
    fn scavengers_find_more() {
        let plain = rate(None, PickupKind::Ammo);
        assert!((plain - SURVIVAL_AMMO_DROP).abs() < 0.02, "{plain}");
        let med = rate(None, PickupKind::Medkit);
        assert!((med - SURVIVAL_MED_DROP).abs() < 0.01, "{med}");
        let scav = Build::from_cards(&[id_of("Scavenger")]);
        let ammo = rate(Some(&scav), PickupKind::Ammo);
        assert!((ammo - SURVIVAL_SCAVENGER_AMMO_DROP).abs() < 0.02, "{ammo}");
        assert!(
            (ammo / plain - 2.0).abs() < 0.2,
            "twice as often: {ammo} {plain}"
        );
        let med = rate(Some(&scav), PickupKind::Medkit);
        assert!((med - SURVIVAL_SCAVENGER_MED_DROP).abs() < 0.02, "{med}");
    }

    #[test]
    fn ammo_thins_out_as_the_waves_go_on() {
        assert_eq!(ammo_share(0), 1.0);
        assert!((ammo_share(10) - 0.9).abs() < 1e-5);
        assert_eq!(ammo_share(60), SURVIVAL_AMMO_FLOOR);
    }
}

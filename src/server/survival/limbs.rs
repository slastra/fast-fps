//! Zombies lose limbs. A hit low on a leg, or out at the side on an arm,
//! wears that limb down, and enough takes it off. Without a leg a zombie
//! crawls, slower, and is hit low as a crawler is; without an arm its blows
//! are weaker, and without both it only bites. Players see the limb come
//! off (`avatar/mob.rs`).
//!
//! Walkers, runners and brutes lose limbs. The others have none to spare: a
//! crawler has no legs, a leaper is folded up, a bloater is all belly.

use bevy::prelude::*;

use super::zombies::{Zombie, crawling_hitbox};
use crate::{
    config::{SURVIVAL_ARM_HEALTH, SURVIVAL_LEG_HEALTH, SURVIVAL_LEGLESS_SPEED},
    net::{Dead, Mob, Pose},
    server::combat::HitLanded,
    survival::protocol::{BRUTE, RUNNER, WALKER},
};

/// The limbs in [`Zombie::limbs`]' order.
pub const LIMBS: [u8; 4] = [Mob::ARM_L, Mob::ARM_R, Mob::LEG_L, Mob::LEG_R];

/// What it takes to shoot off each of a zombie's limbs, given its full
/// health, if its kind loses them.
pub fn limb_health(kind: u8, health: f32) -> Option<[f32; 4]> {
    matches!(kind, WALKER | RUNNER | BRUTE).then(|| {
        let (arm, leg) = (health * SURVIVAL_ARM_HEALTH, health * SURVIVAL_LEG_HEALTH);
        [arm, arm, leg, leg]
    })
}

/// The limb a hit lands on, for a zombie on its feet reaching out. `local`
/// is the hit in the zombie's own frame: meters from its collider center,
/// +x to its right, -z ahead, its feet 0.9 below.
/// `scale` is the body's height against a 1.8 m person's.
pub fn limb_at(local: Vec3, scale: f32) -> Option<u8> {
    // As if on a 1.8 m body, from the feet up.
    let local = Vec3::new(local.x / scale, (local.y + 0.9) / scale - 0.9, local.z);
    let right = local.x > 0.0;
    // Well out at the side, above the shins: an arm hanging there (the
    // brute's club fist hangs to its knees).
    if local.x.abs() > 0.28 && local.y > -0.7 {
        Some(if right { Mob::ARM_R } else { Mob::ARM_L })
    // Below the hips (0.72 m up): a leg.
    } else if local.y < -0.18 {
        Some(if right { Mob::LEG_R } else { Mob::LEG_L })
    // Shoulder height, out past the chest: an arm, reaching or hanging.
    } else if (0.15..0.6).contains(&local.y) && local.x.abs() > 0.16 {
        Some(if right { Mob::ARM_R } else { Mob::ARM_L })
    } else {
        None
    }
}

/// Wear down the limbs hits land on, and take off those worn through.
pub fn sever(
    mut landed: MessageReader<HitLanded>,
    mut zombies: Query<(&mut Zombie, &mut Mob, &Pose), Without<Dead>>,
    mut commands: Commands,
) {
    for h in landed.read() {
        // A headshot is a headshot; a killing blow lets the body fall whole.
        if h.head || h.killed {
            continue;
        }
        let Ok((mut zombie, mut mob, pose)) = zombies.get_mut(h.target) else {
            continue;
        };
        // Once it's down crawling, it's hit as a crawler is: no limbs.
        let Some(mut limbs) = zombie.limbs.filter(|_| zombie.lost & Mob::LEGS == 0) else {
            continue;
        };
        let local = Quat::from_rotation_y(-pose.yaw) * (h.point - pose.pos);
        let Some(limb) = limb_at(local, zombie.scale).filter(|l| zombie.lost & l == 0) else {
            continue;
        };
        let i = LIMBS.iter().position(|&l| l == limb).unwrap_or(0);
        limbs[i] -= h.amount;
        zombie.limbs = Some(limbs);
        if limbs[i] > 0.0 {
            continue;
        }
        zombie.lost |= limb;
        mob.lost = zombie.lost;
        if limb & Mob::LEGS != 0 {
            zombie.speed *= SURVIVAL_LEGLESS_SPEED;
            commands.entity(h.target).insert(crawling_hitbox());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_low_take_legs_and_out_at_the_shoulders_take_arms() {
        // A knee, on its right and its left.
        assert_eq!(limb_at(Vec3::new(0.1, -0.45, -0.2), 1.0), Some(Mob::LEG_R));
        assert_eq!(limb_at(Vec3::new(-0.1, -0.45, -0.2), 1.0), Some(Mob::LEG_L));
        // A reaching arm, from in front.
        assert_eq!(limb_at(Vec3::new(0.25, 0.4, -0.3), 1.0), Some(Mob::ARM_R));
        assert_eq!(limb_at(Vec3::new(-0.25, 0.4, -0.3), 1.0), Some(Mob::ARM_L));
        // The chest and the belly are neither.
        assert_eq!(limb_at(Vec3::new(0.05, 0.3, -0.3), 1.0), None);
        assert_eq!(limb_at(Vec3::new(0.2, -0.05, -0.3), 1.0), None);
        // A 2 m brute's hips are higher: what's its thigh would be a short
        // man's waist.
        assert_eq!(limb_at(Vec3::new(0.1, -0.12, -0.2), 1.11), Some(Mob::LEG_R));
        assert_eq!(limb_at(Vec3::new(0.1, -0.12, -0.2), 1.0), None);
    }

    #[test]
    fn a_hand_hanging_at_the_side_is_an_arm_not_a_leg() {
        // The brute's club fist, 0.7 m up and half a meter out on its right.
        let scale = crate::survival::looks::BRUTE_HEIGHT / 1.8;
        assert_eq!(limb_at(Vec3::new(0.5, -0.2, 0.0), scale), Some(Mob::ARM_R));
        // Its leg, below and nearer in.
        assert_eq!(limb_at(Vec3::new(0.2, -0.4, 0.0), scale), Some(Mob::LEG_R));
        // A person's hand at their left side.
        assert_eq!(limb_at(Vec3::new(-0.36, -0.1, 0.0), 1.0), Some(Mob::ARM_L));
    }

    #[test]
    fn only_walkers_runners_and_brutes_lose_limbs() {
        use crate::survival::protocol::{BLOATER, CRAWLER, LEAPER};
        assert!(limb_health(WALKER, 80.0).is_some());
        for kind in [CRAWLER, BLOATER, LEAPER] {
            assert!(limb_health(kind, 80.0).is_none());
        }
    }
}

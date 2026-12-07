//! How each kind of zombie looks and carries itself: its bodies, its two
//! dot eyes in a color of its own (so kinds can be told apart by their eyes
//! at night), and its gait.
//!
//! Walkers, runners, brutes, crawlers and leapers are people
//! (`avatar/physique.rs`): each kind has [`VARIANTS`] bodies, men and women
//! of its own build in its own clothes, and every zombie is one of them.
//! The bloater is modeled in Blender (`art/blender/bloater.py`), boils and
//! all, on the skeleton of [`BLOATER_BODY`].

use std::sync::OnceLock;

use bevy::prelude::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

use super::protocol::{BLOATER, BRUTE, CRAWLER, LEAPER, RUNNER, WALKER};
use crate::{
    avatar::{
        anim::Gait,
        mob::{MobLook, MobLookAppExt, VARIANTS},
        model,
        physique::{Physique, Variant},
        rig::{Bone, Eyes, Form, Look},
    },
    kit::Part,
};

/// The bloater's body: short, hugely heavy, short in the arm and leg. Its
/// model is built on this skeleton (the numbers at the top of
/// `art/blender/bloater.py`), and it's hit as tall as it is.
pub const BLOATER_BODY: Physique = Physique {
    height: 1.68,
    shoulders: 1.1,
    weight: 1.6,
    arms: 0.92,
    legs: 0.82,
    ..Physique::MALE
};

/// The bloater's model, read once.
fn bloater_parts() -> Vec<(Bone, Part)> {
    static PARTS: OnceLock<Vec<(Bone, Part)>> = OnceLock::new();
    PARTS
        .get_or_init(|| model::read(include_bytes!("../../assets/models/bloater.glb")))
        .clone()
}

/// Its eyes and boils are in the model, glowing.
const BLOATER_FORM: Form = Form {
    parts: bloater_parts,
    eyes: [0.0; 3],
    spread: 0.0,
    eye: 0.0,
};

/// How tall the brute's model is, and where its neck is, above its feet.
pub const BRUTE_HEIGHT: f32 = 2.0;
pub const BRUTE_NECK: f32 = 1.76;

/// The brute's skeleton: its model (`art/blender/brute.py`, generated from
/// its concept sheet) has a long trunk on short legs, so this skeleton's
/// joints, fitted to its hips, shoulders, neck and knees, take a 2.7 m
/// scale. The model itself is [`BRUTE_HEIGHT`] tall, and so is its hitbox.
pub const BRUTE_BODY: Physique = Physique {
    height: 2.7,
    legs: 0.658,
    arms: 1.10,
    shoulders: 0.80,
    hips: 1.10,
    ..Physique::MALE
};

/// The brute's model, read once.
fn brute_parts() -> Vec<(Bone, Part)> {
    static PARTS: OnceLock<Vec<(Bone, Part)>> = OnceLock::new();
    PARTS
        .get_or_init(|| model::read(include_bytes!("../../assets/models/brute.glb")))
        .clone()
}

/// A prisoner in an orange jumpsuit, one arm grown into a club, its eyes in
/// the model.
const BRUTE_FORM: Form = Form {
    parts: brute_parts,
    eyes: [0.0; 3],
    spread: 0.0,
    eye: 0.0,
};

/// A zombie that's one of its kind's people, its eyes in `glow`.
const fn person(glow: Color) -> Look {
    let grey = Color::srgb(0.4, 0.42, 0.36);
    Look {
        eyes: Eyes::Dots,
        physique: Some(Physique::MALE),
        ..Look::new(grey, grey, glow)
    }
}

/// Clothes gone grubby.
fn worn(r: f32, g: f32, b: f32) -> Color {
    Color::srgb(r * 0.85, g * 0.85, b * 0.85)
}

/// Body number `n` of `kind`: the same every time, on every machine. Half
/// are women.
pub fn variant(kind: u8, n: u8) -> Variant {
    let mut rng = StdRng::seed_from_u64(u64::from(kind) << 8 | u64::from(n % VARIANTS));
    let female = n % 2 == 1;
    let base = if female {
        Physique::FEMALE
    } else {
        Physique::MALE
    };
    let mut between = |lo: f32, hi: f32| rng.random_range(lo..=hi);
    let tall = |m: f32| if female { m - 0.12 } else { m };
    let hair = if female { 0.4 } else { 0.0 };
    let (physique, top, bottom) = match kind {
        // Office workers and passers-by: every build, shirts and slacks.
        WALKER => {
            let tops = [
                worn(0.8, 0.78, 0.72),
                worn(0.6, 0.68, 0.8),
                worn(0.7, 0.62, 0.5),
                worn(0.56, 0.57, 0.6),
            ];
            let bottoms = [
                worn(0.18, 0.2, 0.3),
                worn(0.2, 0.2, 0.22),
                worn(0.3, 0.24, 0.18),
            ];
            let heavy = between(0.0, 1.0);
            (
                Physique {
                    height: between(tall(1.7), tall(1.88)),
                    head: between(0.95, 1.08),
                    weight: heavy * heavy * 0.8,
                    limbs: between(0.9, 1.1),
                    hair: hair + between(0.0, 0.5),
                    ..base
                },
                tops[n as usize % tops.len()],
                bottoms[n as usize / 2 % bottoms.len()],
            )
        }
        // Joggers: lean and long-legged, in matching tracksuits.
        RUNNER => {
            let suits = [
                worn(0.2, 0.25, 0.45),
                worn(0.55, 0.18, 0.16),
                worn(0.2, 0.4, 0.28),
                worn(0.35, 0.36, 0.4),
            ];
            let suit = suits[n as usize / 2 % suits.len()];
            (
                Physique {
                    height: between(tall(1.72), tall(1.86)),
                    weight: between(0.0, 0.12),
                    limbs: between(0.82, 0.92),
                    legs: between(1.02, 1.1),
                    hair: hair + between(0.0, 0.3),
                    ..base
                },
                suit,
                suit,
            )
        }
        // One body, modeled (`BRUTE_BODY`).
        BRUTE => (BRUTE_BODY, worn(0.66, 0.3, 0.17), worn(0.66, 0.3, 0.17)),
        // Wasted, long-armed, the legs gone (`crawler_look`).
        CRAWLER => (
            Physique {
                height: between(tall(1.68), tall(1.8)),
                limbs: between(0.78, 0.88),
                arms: between(1.08, 1.16),
                hair: hair + between(0.0, 0.6),
                ..base
            },
            worn(0.36, 0.37, 0.31),
            worn(0.22, 0.22, 0.2),
        ),
        // Gaunt and long in the limb, in dark rags.
        LEAPER => (
            Physique {
                height: between(tall(1.76), tall(1.86)),
                waist: between(0.82, 0.9),
                limbs: between(0.72, 0.82),
                arms: between(1.12, 1.22),
                legs: between(1.0, 1.06),
                hair: hair + between(0.0, 0.6),
                ..base
            },
            worn(0.3, 0.25, 0.2),
            worn(0.2, 0.18, 0.16),
        ),
        // One body, modeled (`BLOATER_BODY`).
        BLOATER => (BLOATER_BODY, worn(0.35, 0.38, 0.65), worn(0.2, 0.21, 0.25)),
        _ => (base, worn(0.5, 0.5, 0.5), worn(0.2, 0.2, 0.22)),
    };
    Variant {
        physique,
        top,
        bottom,
    }
}

/// How each kind moves: walkers shamble, runners lean into a sprint, brutes
/// stomp, bloaters waddle, leapers hunch. Tuned against the concept sheets
/// with `fit` (`gait` changes one while the game runs; see `debug/fit.rs`).
pub fn gait(kind: u8) -> Gait {
    let unarmed = Gait {
        unarmed: true,
        ..default()
    };
    match kind {
        WALKER => Gait {
            shamble: 1.0,
            lean: 0.4,
            reach_low: 0.2,
            reach_short: 0.3,
            ..unarmed
        },
        // A long, lunging stride, arms out ahead and wide.
        RUNNER => Gait {
            shamble: 0.25,
            lean: 0.35,
            stride: 1.0,
            stance: 0.12,
            reach_low: -0.15,
            reach_wide: 0.45,
            ..unarmed
        },
        // Heavy arms held low and close, not reaching far.
        BRUTE => Gait {
            shamble: 0.2,
            lean: 0.12,
            stomp: 1.0,
            stance: 0.06,
            reach_low: 0.3,
            reach_short: 0.5,
            ..unarmed
        },
        // A heavy, rolling walk on short straight legs, hands reaching low
        // round the belly; 1.5 m tall, inside its own hitbox
        // (`server/survival/zombies.rs`).
        BLOATER => Gait {
            shamble: 0.3,
            stomp: 0.5,
            stance: 0.04,
            splay: 0.2,
            reach_low: 0.75,
            reach_short: 0.55,
            reach_wide: 0.35,
            ..unarmed
        },
        // Crouched low and splayed, arms wide, ready to spring; low enough
        // for the crouched hitbox it's given (`players::Hunched`).
        LEAPER => Gait {
            shamble: 0.3,
            lean: 1.0,
            squat: 0.35,
            stance: 0.3,
            splay: 2.0,
            reach_low: 0.8,
            reach_short: 0.3,
            reach_wide: 0.7,
            ..unarmed
        },
        // Hands planted wide as it drags itself along.
        CRAWLER => Gait {
            reach_wide: 0.3,
            ..unarmed
        },
        _ => unarmed,
    }
}

/// A kind's bodies, as `MobLook::vary` wants them.
fn variants(kind: u8) -> fn(u8) -> Variant {
    match kind {
        WALKER => |n| variant(WALKER, n),
        RUNNER => |n| variant(RUNNER, n),
        CRAWLER => |n| variant(CRAWLER, n),
        _ => |n| variant(LEAPER, n),
    }
}

pub(super) fn plugin(app: &mut App) {
    // A crawler's legs are gone; the rest is a person.
    let crawler = Look {
        hide: &[Bone::ThighL, Bone::ShinL, Bone::ThighR, Bone::ShinR],
        ..person(Color::srgb(1.0, 0.25, 0.15))
    };
    let looks = [
        (WALKER, person(Color::srgb(1.0, 0.25, 0.15))),
        (RUNNER, person(Color::srgb(1.0, 0.85, 0.2))),
        (
            BRUTE,
            Look {
                form: Some(BRUTE_FORM),
                physique: Some(BRUTE_BODY),
                ..person(Color::srgb(0.9, 0.2, 1.0))
            },
        ),
        (CRAWLER, crawler),
        // Its boils glow with its eyes.
        (
            BLOATER,
            Look {
                form: Some(BLOATER_FORM),
                physique: Some(BLOATER_BODY),
                ..person(Color::srgb(0.75, 1.0, 0.3))
            },
        ),
        (LEAPER, person(Color::srgb(1.0, 0.35, 0.4))),
    ];
    for (kind, look) in looks {
        app.mob_look(
            kind,
            MobLook {
                look,
                gun: false,
                gait: gait(kind),
                // The bloater and the brute are one body each, modeled.
                vary: (!matches!(kind, BLOATER | BRUTE)).then(|| variants(kind)),
            },
        );
    }
}

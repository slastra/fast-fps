//! The bloater's body, modeled with the shape kit (`kit.rs`) on the players'
//! skeleton: each bone's parts, in that bone's frame, from its concept sheet:
//! a body swollen with glowing boils. The other kinds are people
//! (`avatar/physique.rs`, `looks.rs`).
//!
//! Bone frames, at rest (meters; -z is forward, +x the body's right):
//! - Hips: the joint 0.76 m above the feet.
//! - Torso: from the hips' joint + 0.10 up; the chest is about 0.5 tall.
//! - Head: 0.54 above the torso's joint, the face at z = -0.15.
//! - Arms: shoulders at x = +-0.31, 0.46 up the torso; each bone hangs down
//!   its -y, upper arm and forearm 0.29 each, the hand at -0.27.
//! - Legs: hips at x = +-0.10; thigh and shin 0.37 each, down -y; the sole
//!   at -0.37 in the shin's frame.
//!
//! `inspect bloater three walk 0.25` shows it posed; `fit bloater` checks it
//! against its sheet.

// Bodies read best built part by part, in order.
#![allow(clippy::vec_init_then_push)]

use bevy::prelude::*;

use crate::{
    avatar::rig::{Bone, Form, GLOWS},
    kit::{Part, b, ball, f, up},
};

type Body = Vec<(Bone, Part)>;

/// The bones of each limb: the left one's and the right one's.
const ARMS: [(Bone, Bone, f32); 2] = [
    (Bone::UpperArmL, Bone::ForearmL, -1.0),
    (Bone::UpperArmR, Bone::ForearmR, 1.0),
];
const LEGS: [(Bone, Bone, f32); 2] = [
    (Bone::ThighL, Bone::ShinL, -1.0),
    (Bone::ThighR, Bone::ShinR, 1.0),
];

/// A ragged edge: a zigzag from `x0` to `x1` at height `y`, teeth up to
/// `deep` long hanging below it.
fn hem(x0: f32, x1: f32, y: f32, deep: f32, teeth: usize) -> Vec<(f32, f32)> {
    (0..=teeth * 2)
        .map(|i| {
            let x = x0 + (x1 - x0) * i as f32 / (teeth * 2) as f32;
            // Uneven teeth, so it reads as torn rather than cut.
            let d = deep * [1.0, 0.45, 0.8, 0.3, 1.1, 0.55, 0.9][i % 7];
            (x, if i % 2 == 0 { y } else { y - d })
        })
        .collect()
}

/// What an arm is made of: its sleeve over the upper arm (and down the
/// forearm, `cuff` of its length), the skin and hand, and how thick.
#[derive(Clone, Copy)]
struct Arm {
    sleeve: Option<Color>,
    cuff: f32,
    skin: Color,
    thick: f32,
    /// How far out from the shoulder joint the limb hangs: a fat brute's
    /// arms clear its chest.
    out: f32,
    hand: f32,
}

fn arm(body: &mut Body, a: Arm, upper: Bone, fore: Bone, side: f32) {
    let t = a.thick;
    let x = a.out * side;
    let top = a.sleeve.unwrap_or(a.skin);
    body.push((upper, up(t, t * 1.08, 0.31, [x, -0.14, 0.0], top).sides(6)));
    body.push((
        fore,
        up(t * 0.7, t * 0.86, 0.26, [x, -0.12, 0.0], a.skin).sides(6),
    ));
    if let Some(sleeve) = a.sleeve
        && a.cuff > 0.0
    {
        let len = 0.26 * a.cuff;
        body.push((
            fore,
            up(t * 0.95, t * 0.98, len, [x, -len / 2.0, 0.0], sleeve).sides(6),
        ));
        // Torn at the end.
        let edge: Vec<(f32, f32)> = hem(-t * 0.9, t * 0.9, -len + 0.01, 0.05, 2)
            .into_iter()
            .chain([(t * 0.9, -len + 0.03), (-t * 0.9, -len + 0.03)])
            .collect();
        body.push((fore, f(t * 1.9, &edge, sleeve).x(x)));
    }
    // A big hand with long fingers, curled a little.
    let h = a.hand;
    body.push((
        fore,
        b(
            [h * 0.8, h, h * 1.1],
            [x, -0.28, 0.0],
            0.0,
            a.skin.darker(0.04),
        ),
    ));
    body.push((
        fore,
        b(
            [h * 0.72, h * 0.8, h * 0.32],
            [x, -0.36, -h * 0.3],
            0.3,
            a.skin.darker(0.08),
        ),
    ));
}

/// What a leg is made of: trousers down to `cuff` of the shin, skin below,
/// a shoe or a bare foot, and how thick.
#[derive(Clone, Copy)]
struct Leg {
    trousers: Color,
    cuff: f32,
    skin: Color,
    shoe: Option<Color>,
    thick: f32,
}

fn leg(body: &mut Body, l: Leg, thigh: Bone, shin: Bone) {
    let t = l.thick;
    body.push((
        thigh,
        up(t, t * 1.1, 0.4, [0.0, -0.18, 0.0], l.trousers).sides(6),
    ));
    body.push((
        shin,
        up(t * 0.72, t * 0.86, 0.33, [0.0, -0.16, 0.0], l.skin).sides(6),
    ));
    let len = 0.33 * l.cuff;
    body.push((
        shin,
        up(t * 0.88, t * 0.95, len, [0.0, -len / 2.0, 0.0], l.trousers).sides(6),
    ));
    let edge: Vec<(f32, f32)> = hem(-t * 0.85, t * 0.85, -len + 0.01, 0.05, 2)
        .into_iter()
        .chain([(t * 0.85, -len + 0.03), (-t * 0.85, -len + 0.03)])
        .collect();
    body.push((shin, f(t * 1.8, &edge, l.trousers)));
    match l.shoe {
        Some(shoe) => {
            body.push((
                shin,
                b([t * 1.4, 0.08, 0.25], [0.0, -0.33, -0.05], 0.0, shoe),
            ));
            body.push((
                shin,
                b(
                    [t * 1.45, 0.03, 0.26],
                    [0.0, -0.36, -0.05],
                    0.0,
                    shoe.lighter(0.06),
                ),
            ));
        }
        None => {
            body.push((
                shin,
                b(
                    [t * 1.2, 0.06, 0.22],
                    [0.0, -0.34, -0.05],
                    0.0,
                    l.skin.darker(0.05),
                ),
            ));
            body.push((
                shin,
                b(
                    [t * 1.2, 0.04, 0.06],
                    [0.0, -0.35, -0.17],
                    0.0,
                    l.skin.darker(0.1),
                ),
            ));
        }
    }
}

// ---- Bloater: swollen, covered in glowing boils -----------------------------------

const SKIN_F: Color = Color::srgb(0.38, 0.4, 0.3);
const VEST: Color = Color::srgb(0.47, 0.45, 0.37);
const SHORTS: Color = Color::srgb(0.17, 0.18, 0.17);
/// How far the bloater's belly bulges: 1 is a fat man's.
const BULGE: f32 = 1.5;

fn bloater() -> Body {
    // How far the belly bulges past a fat man's, across and front to back.
    let w = BULGE;
    let mut body = Body::new();
    // A tiny head perched on top of it all.
    body.push((
        Bone::Head,
        b(
            [0.17, 0.15, 0.17],
            [0.0, 0.11, -0.1],
            0.0,
            SKIN_F.darker(0.06),
        ),
    ));
    // The belly: one great ball, an undershirt stretched over its top half
    // and torn short of the bottom.
    body.push((
        Bone::Torso,
        ball([0.5 * w, 0.5, 0.44 * w], [0.0, 0.14, -0.04], SKIN_F),
    ));
    body.push((
        Bone::Torso,
        ball([0.52 * w, 0.38, 0.46 * w], [0.0, 0.3, -0.04], VEST),
    ));
    for (x, z, turn) in [
        (-0.22, -0.4, 0.5),
        (0.0, -0.45, 0.0),
        (0.22, -0.4, -0.5),
        (-0.2, 0.33, 2.6),
        (0.18, 0.34, -2.6),
    ] {
        let flap: Vec<(f32, f32)> = hem(-0.1, 0.1, 0.0, 0.12, 2)
            .into_iter()
            .chain([(0.1, 0.06), (-0.1, 0.06)])
            .collect();
        body.push((
            Bone::Torso,
            f(0.012, &flap, VEST).yaw(turn).at([x * w, 0.02, z * w]),
        ));
    }
    body.push((
        Bone::Hips,
        b([0.5, 0.22, 0.36], [0.0, -0.02, 0.0], 0.0, SHORTS),
    ));
    // Boils, glowing, all over the belly and back.
    let boils = [
        (0.24, 0.46, -0.3, 0.06),
        (-0.3, 0.34, -0.3, 0.05),
        (0.08, 0.06, -0.45, 0.065),
        (-0.17, -0.04, -0.4, 0.05),
        (0.36, 0.06, -0.27, 0.045),
        (0.0, 0.52, 0.26, 0.06),
        (-0.3, 0.24, 0.3, 0.05),
        (0.26, 0.0, 0.34, 0.055),
        (0.47, 0.25, 0.0, 0.045),
        (-0.48, 0.12, -0.05, 0.05),
    ];
    for (x, y, z, r) in boils {
        body.push((
            Bone::Torso,
            ball([r, r, r * 0.7], [x * w, y, z * w], Color::WHITE).tagged(GLOWS),
        ));
    }
    for (upper, fore, side) in ARMS {
        let a = Arm {
            sleeve: None,
            cuff: 0.0,
            skin: SKIN_F,
            thick: 0.12,
            out: 0.0,
            hand: 0.13,
        };
        arm(&mut body, a, upper, fore, side);
        // The shoulders are buried in the belly, too deep for the arms to
        // clear it: fat upper arms set into its sides, high up, and the
        // forearms and hands come out below them.
        body.push((
            Bone::Torso,
            up(0.13, 0.12, 0.4, [side * 0.52 * w, 0.24, 0.0], SKIN_F)
                .roll(-0.2 * side)
                .sides(6),
        ));
    }
    for (thigh, shin, _) in LEGS {
        let l = Leg {
            trousers: SHORTS,
            cuff: 0.2,
            skin: SKIN_F,
            shoe: None,
            thick: 0.12,
        };
        leg(&mut body, l, thigh, shin);
    }
    body
}

pub const BLOATER: Form = Form {
    parts: bloater,
    eyes: [0.0, 0.13, -0.187],
    spread: 0.07,
    eye: 0.03,
};

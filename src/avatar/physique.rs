//! A body made from a handful of numbers. There is one body; `male` and
//! `female` are two settings of it. Its trunk and limbs are lofts, runs of
//! cross-sections (`lowpoly::loft`), and the numbers set each section's
//! width and depth: weight widens and deepens all of them, most at the
//! belly; bust pushes the chest's section forward, so the chest is one
//! sloping plane. The same numbers size the skeleton ([`Frame`]), so a
//! long-legged body takes longer steps and a long-armed one reaches
//! farther.
//!
//! `inspect female three walk 0 weight 0.8` shows one; see
//! `src/debug/showgun.rs`.

use bevy::prelude::*;

use super::rig::{ARM, BONE_COUNT, Bone, FEET_Y, LEG, SKELETON};
use crate::kit::{Part, b, loft};

/// What a body is shaped by. `height` is in meters; `bust`, `weight` and
/// `hair` run from 0 (none) to 1; the rest are multipliers, 1 a man's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physique {
    pub height: f32,
    pub head: f32,
    /// How broad across the shoulders.
    pub shoulders: f32,
    /// How deep the chest is, front to back.
    pub chest: f32,
    pub bust: f32,
    pub waist: f32,
    /// How broad across the hips.
    pub hips: f32,
    pub weight: f32,
    /// Length of the arms and of the legs.
    pub arms: f32,
    pub legs: f32,
    /// How thick the arms and legs are, before weight.
    pub limbs: f32,
    /// Down the back of the head: 0 cropped, 1 to the shoulders.
    pub hair: f32,
}

impl Physique {
    pub const MALE: Self = Self {
        height: 1.8,
        head: 1.0,
        shoulders: 1.0,
        chest: 1.0,
        bust: 0.0,
        waist: 1.0,
        hips: 1.0,
        weight: 0.0,
        arms: 1.0,
        legs: 1.0,
        limbs: 1.0,
        hair: 0.0,
    };

    pub const FEMALE: Self = Self {
        height: 1.7,
        shoulders: 0.86,
        bust: 0.6,
        waist: 0.85,
        hips: 1.12,
        limbs: 0.85,
        hair: 0.8,
        ..Self::MALE
    };

    /// A setting by name, `male` or `female`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "male" => Some(Self::MALE),
            "female" => Some(Self::FEMALE),
            _ => None,
        }
    }

    /// The field called `name`, to set from the console.
    pub fn field(&mut self, name: &str) -> Option<&mut f32> {
        Some(match name {
            "height" => &mut self.height,
            "head" => &mut self.head,
            "shoulders" => &mut self.shoulders,
            "chest" => &mut self.chest,
            "bust" => &mut self.bust,
            "waist" => &mut self.waist,
            "hips" => &mut self.hips,
            "weight" => &mut self.weight,
            "arms" => &mut self.arms,
            "legs" => &mut self.legs,
            "limbs" => &mut self.limbs,
            "hair" => &mut self.hair,
            _ => return None,
        })
    }

    pub const FIELDS: &str =
        "height head shoulders chest bust waist hips weight arms legs limbs hair";

    /// Everything but height scales with this: the player's skeleton is
    /// 1.8 m.
    pub fn scale(&self) -> f32 {
        self.height / 1.8
    }

    /// How thick an arm and a leg are, weight and all.
    fn thickness(&self) -> (f32, f32) {
        let s = self.scale() * self.limbs;
        (
            0.055 * s * (1.0 + 0.6 * self.weight),
            0.075 * s * (1.0 + 0.7 * self.weight),
        )
    }

    /// Its skeleton.
    pub fn frame(&self) -> Frame {
        let s = self.scale();
        let leg = (LEG.0 * s * self.legs, LEG.1 * s * self.legs);
        let arm = (ARM.0 * s * self.arms, ARM.1 * s * self.arms);
        // Heavy thighs and a heavy trunk set the legs and arms apart.
        let wide = 1.0 + 0.35 * self.weight;
        let mut offsets = Frame::PLAYER.offsets;
        for (i, def) in SKELETON.iter().enumerate() {
            let o = Vec3::from(def.offset);
            offsets[i] = match def.bone {
                // The hips sit on top of the legs, the feet on the ground.
                Bone::Hips => Vec3::new(0.0, FEET_Y + leg.0 + leg.1 + 0.02 * s, 0.0),
                Bone::ThighL | Bone::ThighR => Vec3::new(o.x * self.hips * wide, o.y, o.z) * s,
                Bone::UpperArmL | Bone::UpperArmR => {
                    Vec3::new(o.x * self.shoulders * (1.0 + 0.15 * self.weight), o.y, o.z) * s
                }
                Bone::ForearmL | Bone::ForearmR => Vec3::new(0.0, -arm.0, 0.0),
                Bone::ShinL | Bone::ShinR => Vec3::new(0.0, -leg.0, 0.0),
                Bone::Torso | Bone::Head => o * s,
            };
        }
        Frame { offsets, arm, leg }
    }
}

impl Physique {
    /// How far above the collider center (0.9 m above the feet) its head
    /// starts, standing: where a headshot begins (`server/combat.rs`).
    pub fn head_line(&self) -> f32 {
        let frame = self.frame();
        frame.offset(Bone::Hips).y + frame.offset(Bone::Torso).y + frame.offset(Bone::Head).y
            - 0.02 * self.scale()
    }

    /// How far its body reaches out from its middle, round about: the
    /// round of a solid body for others to bump into (`avatar/mob.rs`,
    /// `server/survival/infection.rs`). Weight widens it most.
    pub fn radius(&self) -> f32 {
        (0.22 + 0.13 * self.weight) * self.scale()
    }
}

/// One of a kind's bodies: its shape, and the colors of its top and
/// trousers.
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub physique: Physique,
    pub top: Color,
    pub bottom: Color,
}

/// A skeleton's sizes: where each joint sits in its parent at rest, and how
/// long the arms' and legs' bones are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub offsets: [Vec3; BONE_COUNT],
    pub arm: (f32, f32),
    pub leg: (f32, f32),
}

impl Frame {
    /// A player's.
    pub const PLAYER: Self = {
        let mut offsets = [Vec3::ZERO; BONE_COUNT];
        let mut i = 0;
        while i < BONE_COUNT {
            let o = SKELETON[i].offset;
            offsets[i] = Vec3::new(o[0], o[1], o[2]);
            i += 1;
        }
        Self {
            offsets,
            arm: ARM,
            leg: LEG,
        }
    };

    pub fn offset(&self, bone: Bone) -> Vec3 {
        self.offsets[bone.index()]
    }

    /// How long the arms are against a player's, to scale where its hands
    /// go; and the legs, for its steps.
    pub fn reach(&self) -> f32 {
        (self.arm.0 + self.arm.1) / (ARM.0 + ARM.1)
    }

    pub fn stride(&self) -> f32 {
        (self.leg.0 + self.leg.1) / (LEG.0 + LEG.1)
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self::PLAYER
    }
}

/// What a body is painted: bare skin, the top, the trousers, shoes and
/// hair. A placeholder until bodies get skins.
#[derive(Clone, Copy, Debug)]
pub struct Paints {
    pub skin: Color,
    pub top: Color,
    pub bottom: Color,
    pub shoes: Color,
    pub hair: Color,
}

impl Paints {
    pub const ZOMBIE: Self = Self {
        skin: Color::srgb(0.43, 0.49, 0.38),
        top: Color::srgb(0.3, 0.38, 0.52),
        bottom: Color::srgb(0.2, 0.21, 0.25),
        shoes: Color::srgb(0.1, 0.1, 0.11),
        hair: Color::srgb(0.16, 0.13, 0.11),
    };
}

/// How big the head is, a side of its block.
fn head_size(p: &Physique) -> f32 {
    0.26 * p.scale() * p.head
}

/// The eyes: where they sit (between them, in the head's frame), how far
/// apart, and how big.
pub fn eyes(p: &Physique) -> ([f32; 3], f32, f32) {
    let h = head_size(p);
    let face = h * (1.0 + 0.1 * p.weight) * 0.95 / 2.0;
    (
        [0.0, 0.05 * p.scale() + 0.55 * h, -face - 0.005],
        0.38 * h,
        0.17 * h,
    )
}

/// A limb: a loft down its bone's -y through `(y, radius)` sections, top
/// first, round enough at six sides.
fn limb(sections: &[(f32, f32)], color: Color) -> Part {
    let rings: Vec<[f32; 4]> = sections.iter().rev().map(|&(y, r)| [y, r, r, r]).collect();
    loft(&rings, 6, color)
}

/// A body's parts, each in its bone's frame, scaled by its [`Frame`]: the
/// joint is the origin, the body faces -z, and +x is its right.
pub fn body(p: &Physique, paints: &Paints) -> Vec<(Bone, Part)> {
    let s = p.scale();
    let frame = p.frame();
    let fat = p.weight;
    let mut parts = Vec::new();
    let (arm_t, leg_t) = p.thickness();

    // --- Trunk: from the waist (the torso's joint) to the neck. Each
    // section is [height, half-width, forward, back].
    let shoulder = frame.offset(Bone::UpperArmR).x;
    let neck_y = frame.offset(Bone::Head).y;
    let chest = p.chest * s;
    // A gut is fullest low, just above the belt, and rounds off above and
    // below it, into the pelvis.
    let gut = |k: f32| (0.1 + k * fat) * s;
    let waist = 0.17 * s * p.waist * (1.0 + 0.65 * fat);
    let back = (0.1 + 0.06 * fat) * s;
    let trunk = [
        [0.0, waist, gut(0.26), back],
        [
            0.07 * s,
            0.18 * s * p.waist * (1.0 + 0.72 * fat),
            gut(0.28),
            back,
        ],
        [
            0.17 * s,
            0.19 * s * p.waist * (1.0 + 0.5 * fat),
            gut(0.17),
            back,
        ],
        [
            0.3 * s,
            0.72 * shoulder,
            (0.11 + 0.07 * p.bust + 0.05 * fat) * chest,
            0.11 * chest * (1.0 + 0.3 * fat),
        ],
        [0.44 * s, 0.88 * shoulder, 0.09 * chest, 0.1 * chest],
        [
            neck_y - 0.02 * s,
            0.1 * s * (1.0 + 0.5 * fat),
            0.06 * s,
            0.06 * s,
        ],
    ];
    parts.push((Bone::Torso, loft(&trunk, 10, paints.top)));

    // --- Pelvis: from the crotch up to meet the trunk's waist, the gut's
    // underside curving in to it.
    let hip = frame.offset(Bone::ThighR).x + leg_t;
    let up_to = frame.offset(Bone::Torso).y;
    let pelvis = [
        [-0.13 * s, hip * 0.88, gut(0.04), back],
        [0.0, hip.max(waist) * 0.96, gut(0.18), back],
        [up_to, waist.max(hip * 0.9), gut(0.26), back],
    ];
    parts.push((Bone::Hips, loft(&pelvis, 10, paints.bottom)));

    // --- Head: a neck, a block of a head (fuller with weight), hair.
    let h = head_size(p);
    let neck = 0.05 * s * (1.0 + 0.6 * fat);
    parts.push((
        Bone::Head,
        limb(&[(0.08 * s, neck * 0.9), (-0.03 * s, neck)], paints.skin),
    ));
    let wide = h * (1.0 + 0.1 * fat);
    let base = 0.05 * s;
    parts.push((
        Bone::Head,
        b(
            [wide * 0.88, h, wide * 0.95],
            [0.0, base + h / 2.0, 0.0],
            0.0,
            paints.skin,
        ),
    ));
    let top = base + h;
    parts.push((
        Bone::Head,
        b(
            [wide * 0.92, h * 0.14, wide * 0.99],
            [0.0, top - h * 0.03, 0.005],
            0.0,
            paints.hair,
        ),
    ));
    if p.hair > 0.05 {
        let long = h * 1.05 * p.hair;
        parts.push((
            Bone::Head,
            b(
                [wide * 0.96, long, h * 0.3],
                [0.0, top - long / 2.0, wide * 0.4],
                0.0,
                paints.hair,
            ),
        ));
    }

    // --- Arms: sleeves on the upper arms, bare forearms and hands.
    let (a0, a1) = frame.arm;
    for (upper, fore) in [
        (Bone::UpperArmL, Bone::ForearmL),
        (Bone::UpperArmR, Bone::ForearmR),
    ] {
        parts.push((
            upper,
            limb(
                &[
                    (0.04 * s, arm_t * 1.1),
                    (-0.4 * a0, arm_t * (1.1 + 0.25 * fat)),
                    (-a0, arm_t * 0.85),
                ],
                paints.top,
            ),
        ));
        parts.push((
            fore,
            limb(&[(0.0, arm_t * 0.85), (-a1, arm_t * 0.68)], paints.skin),
        ));
        parts.push((
            fore,
            b(
                [arm_t * 1.3, 0.1 * s, arm_t * 1.8],
                [0.0, -a1 - 0.03 * s, 0.0],
                0.0,
                paints.skin,
            ),
        ));
    }

    // --- Legs: trousers, a calf, shoes.
    let (l0, l1) = frame.leg;
    for (thigh, shin) in [(Bone::ThighL, Bone::ShinL), (Bone::ThighR, Bone::ShinR)] {
        parts.push((
            thigh,
            limb(
                &[(0.05 * s, leg_t * (1.15 + 0.2 * fat)), (-l0, leg_t * 0.82)],
                paints.bottom,
            ),
        ));
        parts.push((
            shin,
            limb(
                &[
                    (0.0, leg_t * 0.82),
                    (-0.35 * l1, leg_t * 0.88),
                    (-l1 + 0.06 * s, leg_t * 0.58),
                ],
                paints.bottom,
            ),
        ));
        parts.push((
            shin,
            b(
                [leg_t * 1.5, 0.08 * s, 0.25 * s],
                [0.0, -l1 + 0.04 * s, -0.05 * s],
                0.0,
                paints.shoes,
            ),
        ));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_male_at_its_defaults_has_the_players_skeleton() {
        let frame = Physique::MALE.frame();
        for (a, b) in frame.offsets.iter().zip(Frame::PLAYER.offsets) {
            assert!(a.distance(b) < 1e-4, "{a} vs {b}");
        }
        assert_eq!(frame.arm, ARM);
        assert_eq!(frame.leg, LEG);
    }

    /// How far forward and back a body's trunk reaches.
    fn trunk_depth(p: &Physique) -> (f32, f32) {
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let parts: Vec<Part> = body(p, &Paints::ZOMBIE)
            .into_iter()
            .filter(|(bone, _)| *bone == Bone::Torso)
            .map(|(_, part)| part)
            .collect();
        let mesh = crate::kit::merge(&parts, &mut rng);
        crate::lowpoly::positions(&mesh)
            .iter()
            .fold((0.0, 0.0), |(f, b), v| {
                (f32::max(f, -v.z), f32::max(b, v.z))
            })
    }

    #[test]
    fn weight_pushes_the_belly_out_and_a_bust_the_chest() {
        let (lean, _) = trunk_depth(&Physique::MALE);
        let (heavy, _) = trunk_depth(&Physique {
            weight: 1.0,
            ..Physique::MALE
        });
        assert!(heavy > lean + 0.1, "{lean} -> {heavy}");
        let (flat, _) = trunk_depth(&Physique {
            bust: 0.0,
            ..Physique::FEMALE
        });
        let (bust, _) = trunk_depth(&Physique::FEMALE);
        assert!(bust > flat + 0.02, "{flat} -> {bust}");
    }

    #[test]
    fn a_players_head_starts_where_the_server_thinks() {
        // `combat::head_line` standing: 0.48.
        let line = Physique::MALE.head_line();
        assert!((line - 0.48).abs() < 0.03, "{line}");
        let tall = Physique {
            height: 2.0,
            ..Physique::MALE
        };
        assert!(tall.head_line() > 0.6);
    }

    #[test]
    fn longer_legs_raise_the_hips_and_keep_the_feet_down() {
        let p = Physique {
            legs: 1.2,
            ..Physique::MALE
        };
        let frame = p.frame();
        let hips = frame.offset(Bone::Hips).y;
        assert!(hips > Frame::PLAYER.offset(Bone::Hips).y);
        // Straight legs reach the ground.
        assert!((hips - frame.leg.0 - frame.leg.1 - FEET_Y - 0.02).abs() < 1e-4);
    }
}

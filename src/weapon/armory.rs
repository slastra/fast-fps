//! What each weapon looks like: every model, built from the kit in
//! `models.rs`.
//!
//! Model space is meters at full size, -Z forward, +Y up, origin near the
//! trigger. Outlines for [`s`] are drawn from the side as (z, y) points.
//! Players see a gun from behind and from its left, so the left side and
//! the top are where detail pays. `inspect <weapon> <view>` in the console
//! shows a model straight on from any side, to check it.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{
    WeaponKind,
    models::{GunModel, Moves, Piece},
};
use crate::kit::{Part, b, ball, c, s, t};

const METAL: Color = Color::srgb(0.11, 0.11, 0.13);
const WORN: Color = Color::srgb(0.2, 0.2, 0.22);
const WOOD: Color = Color::srgb(0.42, 0.22, 0.1);
const DARK_WOOD: Color = Color::srgb(0.28, 0.15, 0.08);
const POLYMER: Color = Color::srgb(0.07, 0.07, 0.08);
const OLIVE: Color = Color::srgb(0.24, 0.27, 0.16);
const STEEL: Color = Color::srgb(0.55, 0.57, 0.6);
const DRAB: Color = Color::srgb(0.2, 0.24, 0.13);
const BRASS: Color = Color::srgb(0.62, 0.45, 0.18);
const BAKELITE: Color = Color::srgb(0.5, 0.2, 0.08);
const RUBBER: Color = Color::srgb(0.045, 0.045, 0.05);
const RED: Color = Color::srgb(0.62, 0.1, 0.08);
const WHITE: Color = Color::srgb(0.85, 0.85, 0.82);
const EDGE: Color = Color::srgb(0.8, 0.82, 0.85);
const BLUED: Color = Color::srgb(0.1, 0.11, 0.15);
const LENS: Color = Color::srgb(0.25, 0.55, 0.6);
const FLINT: Color = Color::srgb(0.3, 0.28, 0.25);

/// The model of `kind`.
pub fn model(kind: WeaponKind) -> GunModel {
    match kind {
        WeaponKind::Ak => ak(),
        WeaponKind::Mp5 => mp5(),
        WeaponKind::Glock => glock(),
        WeaponKind::Shotgun => shotgun(),
        WeaponKind::Sniper => sniper(),
        WeaponKind::Knife => knife(),
        WeaponKind::Grenade => grenade(),
        WeaponKind::Flintlock => flintlock(),
    }
}

// ---- Shared pieces --------------------------------------------------------------

/// The outline of a strap `thick` across, following `path` (z, y points):
/// a trigger guard, a grenade's spoon.
fn strap(path: &[(f32, f32)], thick: f32) -> Vec<(f32, f32)> {
    let p: Vec<Vec2> = path.iter().map(|&(z, y)| Vec2::new(z, y)).collect();
    let n = p.len();
    let side = |a: Vec2, b: Vec2| (b - a).normalize_or_zero().perp();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let normal = if i == 0 {
            side(p[0], p[1])
        } else if i == n - 1 {
            side(p[n - 2], p[n - 1])
        } else {
            // Mitered, so the strap keeps its thickness round a bend.
            let (a, b) = (side(p[i - 1], p[i]), side(p[i], p[i + 1]));
            let m = (a + b).normalize_or_zero();
            m / m.dot(a).max(0.5)
        };
        left.push(p[i] + normal * thick / 2.0);
        right.push(p[i] - normal * thick / 2.0);
    }
    left.into_iter()
        .chain(right.into_iter().rev())
        .map(|v| (v.x, v.y))
        .collect()
}

/// A trigger guard: one strap along `path`, `size` (thick, wide), from
/// inside the frame in front of the trigger, down, back, and up into the grip
/// (or the frame) behind it. And the trigger, hanging from the frame at
/// `trigger` (z, y), its blade curving forward; `reach` scales how far down
/// it hangs.
fn guard(
    path: &[(f32, f32)],
    size: (f32, f32),
    trigger: (f32, f32),
    reach: f32,
    color: Color,
) -> Vec<Part> {
    let (z, y) = trigger;
    let blade: Vec<(f32, f32)> = [
        (-0.0045, 0.004),
        (0.0045, 0.004),
        (0.004, -0.01),
        (0.001, -0.021),
        (-0.0055, -0.029),
        (-0.0105, -0.031),
        (-0.008, -0.025),
        (-0.0045, -0.016),
        (-0.004, -0.006),
    ]
    .iter()
    .map(|&(dz, dy)| (z + dz, y + dy * reach))
    .collect();
    vec![
        s(size.1, &strap(path, size.0), color),
        s(0.007, &blade, WORN),
    ]
}

// ---- AK -------------------------------------------------------------------------

/// An AK magazine from the side: an even curve forward from its top at
/// `top` (z, y), a little deeper at the bottom than the top. Returns the
/// outline, and the floor plate's outline at its end.
fn banana(top: (f32, f32)) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    const STEPS: usize = 10;
    const LENGTH: f32 = 0.22;
    // At `t` along it: which way is down the magazine, and which way is
    // forward across it. Nearly straight down at the top, well forward at
    // the bottom (forward is -z).
    let frame = |t: f32| {
        let a = 0.1 + 0.62 * t;
        (Vec2::new(-a.sin(), -a.cos()), Vec2::new(-a.cos(), a.sin()))
    };
    let half = |t: f32| (0.064 + 0.014 * t) / 2.0;
    let mut center = Vec2::new(top.0, top.1);
    let (mut front, mut back) = (Vec::new(), Vec::new());
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let (down, ahead) = frame(t);
        front.push(center + ahead * half(t));
        back.push(center - ahead * half(t));
        if i < STEPS {
            center += down * LENGTH / STEPS as f32;
        }
    }
    // The floor plate: square to the end, a little proud of the sides.
    let (down, ahead) = frame(1.0);
    let w = half(1.0) + 0.003;
    let plate = [
        center + ahead * w - down * 0.006,
        center + ahead * w + down * 0.007,
        center - ahead * w + down * 0.007,
        center - ahead * w - down * 0.006,
    ];
    let outline = front.into_iter().chain(back.into_iter().rev());
    (
        outline.map(|v| (v.x, v.y)).collect(),
        plate.iter().map(|v| (v.x, v.y)).collect(),
    )
}

/// The AK-47: a stamped receiver, wooden handguards and stock, a bakelite
/// grip, the curved steel magazine, a slanted muzzle and a cleaning rod.
fn ak() -> GunModel {
    let (mag, plate) = banana((-0.139, -0.03));
    let mut parts = vec![
        s(
            0.056,
            &[
                (0.11, -0.035),
                (0.11, 0.034),
                (-0.22, 0.034),
                (-0.22, -0.04),
                (0.07, -0.04),
            ],
            METAL,
        ),
        // Dust cover, and on the right the ejection port, the charging
        // handle and the selector lever.
        s(
            0.05,
            &[
                (0.1, 0.034),
                (0.085, 0.058),
                (-0.15, 0.062),
                (-0.19, 0.05),
                (-0.2, 0.034),
            ],
            WORN,
        ),
        b([0.004, 0.02, 0.075], [0.0275, 0.04, -0.1], 0.0, POLYMER),
        b([0.03, 0.012, 0.014], [0.04, 0.036, -0.135], 0.0, STEEL).moves(Piece::Handle),
        b([0.003, 0.01, 0.09], [0.0285, 0.004, -0.02], 0.12, WORN),
        // Rivets on the left, where the receiver is plain.
        b([0.003, 0.006, 0.006], [-0.0285, -0.022, -0.18], 0.0, WORN),
        b([0.003, 0.006, 0.006], [-0.0285, -0.022, -0.06], 0.0, WORN),
        b([0.003, 0.006, 0.006], [-0.0285, -0.022, 0.05], 0.0, WORN),
        // Rear sight.
        b([0.03, 0.02, 0.05], [0.0, 0.058, -0.215], 0.0, METAL),
        b([0.012, 0.006, 0.07], [0.0, 0.071, -0.19], 0.06, WORN),
        // Barrel, gas tube and gas block.
        c(0.0105, 0.5, [0.0, 0.018, -0.47], METAL),
        c(0.011, 0.2, [0.0, 0.052, -0.34], WORN),
        s(
            0.026,
            &[
                (-0.43, 0.005),
                (-0.43, 0.064),
                (-0.455, 0.064),
                (-0.47, 0.005),
            ],
            METAL,
        ),
        // Wooden handguards and their retainer.
        s(
            0.056,
            &[
                (-0.225, -0.028),
                (-0.225, 0.024),
                (-0.42, 0.024),
                (-0.42, -0.012),
                (-0.395, -0.028),
            ],
            WOOD,
        ),
        s(
            0.046,
            &[
                (-0.235, 0.036),
                (-0.235, 0.068),
                (-0.405, 0.068),
                (-0.405, 0.036),
            ],
            WOOD,
        ),
        b([0.058, 0.05, 0.012], [0.0, 0.0, -0.426], 0.0, METAL),
        // Front sight, slanted muzzle, cleaning rod.
        s(
            0.02,
            &[
                (-0.615, 0.008),
                (-0.615, 0.078),
                (-0.632, 0.078),
                (-0.648, 0.008),
            ],
            METAL,
        ),
        b([0.004, 0.02, 0.014], [-0.011, 0.086, -0.624], 0.0, METAL),
        b([0.004, 0.02, 0.014], [0.011, 0.086, -0.624], 0.0, METAL),
        t(0.013, 0.0155, 0.036, [0.0, 0.018, -0.738], METAL),
        c(0.0035, 0.27, [0.0, -0.002, -0.58], WORN),
        // The magazine, its floor plate, and the release lever behind it.
        s(0.034, &mag, WORN).moves(Piece::Mag),
        s(0.037, &plate, METAL).moves(Piece::Mag),
        b([0.012, 0.018, 0.008], [0.0, -0.055, -0.101], 0.15, METAL),
        // Bakelite grip, wooden stock with a steel butt plate.
        s(
            0.034,
            &[
                (-0.005, -0.036),
                (0.048, -0.036),
                (0.092, -0.14),
                (0.045, -0.152),
                (0.012, -0.07),
            ],
            BAKELITE,
        ),
        s(
            0.044,
            &[
                (0.108, 0.03),
                (0.108, -0.03),
                (0.375, -0.095),
                (0.375, 0.012),
            ],
            WOOD,
        ),
        b([0.046, 0.112, 0.008], [0.0, -0.041, 0.379], 0.0, METAL),
    ];
    // From the receiver behind the magazine, down, back, and up into the
    // grip's front.
    parts.extend(guard(
        &[
            (-0.097, -0.035),
            (-0.097, -0.082),
            (-0.089, -0.09),
            (0.003, -0.09),
            (0.022, -0.076),
        ],
        (0.0065, 0.013),
        (-0.06, -0.04),
        1.0,
        METAL,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.018, -0.757),
        rest: Vec3::new(0.2, -0.19, -0.38),
        pivots: vec![(Piece::Mag, Vec3::new(0.0, -0.03, -0.139))],
    }
}

// ---- MP5 ------------------------------------------------------------------------

/// The MP5SD: a rounded receiver, a polymer trigger housing and grip, the
/// slim curved magazine, a fat ribbed handguard around its suppressor, and a
/// retractable stock.
fn mp5() -> GunModel {
    let mut parts = vec![
        // The rounded receiver and its end cap.
        c(0.026, 0.25, [0.0, 0.03, -0.045], METAL),
        c(0.027, 0.012, [0.0, 0.03, 0.086], WORN),
        // Rear drum sight.
        b([0.022, 0.02, 0.034], [0.0, 0.058, 0.045], 0.0, METAL),
        c(0.014, 0.028, [0.0, 0.072, 0.045], WORN),
        // Trigger housing and grip, in one piece, with the selector's marks
        // and lever on the left.
        s(
            0.04,
            &[
                (-0.06, 0.01),
                (0.06, 0.01),
                (0.06, -0.03),
                (0.095, -0.135),
                (0.045, -0.148),
                (0.012, -0.045),
                (-0.06, -0.045),
            ],
            POLYMER,
        ),
        b([0.003, 0.008, 0.008], [-0.0215, -0.006, 0.03], 0.0, RED),
        b([0.003, 0.008, 0.008], [-0.0215, -0.006, 0.044], 0.0, WHITE),
        b([0.004, 0.006, 0.03], [-0.0215, -0.02, 0.03], 0.4, WORN),
        // Magazine well and the slim curved magazine.
        s(
            0.036,
            &[
                (-0.065, 0.005),
                (-0.125, 0.005),
                (-0.13, -0.06),
                (-0.07, -0.06),
            ],
            METAL,
        ),
        s(
            0.028,
            &[
                (-0.074, -0.055),
                (-0.126, -0.055),
                (-0.14, -0.13),
                (-0.165, -0.2),
                (-0.185, -0.235),
                (-0.135, -0.262),
                (-0.112, -0.2),
                (-0.09, -0.125),
            ],
            WORN,
        )
        .moves(Piece::Mag),
        // A fat ribbed handguard around the suppressor, and the tube ahead.
        c(0.03, 0.2, [0.0, 0.018, -0.235], POLYMER),
        c(0.0245, 0.2, [0.0, 0.018, -0.43], WORN),
        c(0.02, 0.012, [0.0, 0.018, -0.536], METAL),
        // Cocking tube and handle, front sight.
        c(0.012, 0.17, [0.0, 0.058, -0.245], METAL),
        b([0.03, 0.01, 0.012], [-0.026, 0.058, -0.29], 0.0, WORN).moves(Piece::Handle),
        b([0.014, 0.026, 0.014], [0.0, 0.08, -0.32], 0.0, METAL),
        c(0.018, 0.016, [0.0, 0.092, -0.32], METAL),
        // Retractable stock: two rails and a butt plate.
        b([0.008, 0.01, 0.22], [0.027, 0.03, 0.17], 0.0, METAL),
        b([0.008, 0.01, 0.22], [-0.027, 0.03, 0.17], 0.0, METAL),
        s(
            0.064,
            &[
                (0.275, 0.062),
                (0.275, -0.06),
                (0.29, -0.072),
                (0.297, 0.062),
            ],
            POLYMER,
        ),
    ];
    for z in [-0.165, -0.205, -0.245, -0.285, -0.325] {
        parts.push(c(0.0325, 0.008, [0.0, 0.018, z], METAL));
    }
    // Part of the housing: from its underside behind the magazine well,
    // down, back, and up into the grip.
    parts.extend(guard(
        &[
            (-0.052, -0.04),
            (-0.052, -0.08),
            (-0.044, -0.088),
            (0.009, -0.088),
            (0.028, -0.075),
        ],
        (0.0075, 0.016),
        (-0.027, -0.045),
        1.0,
        POLYMER,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.018, -0.545),
        rest: Vec3::new(0.19, -0.18, -0.36),
        pivots: vec![(Piece::Mag, Vec3::new(0.0, -0.055, -0.1))],
    }
}

// ---- Glock ----------------------------------------------------------------------

/// A service pistol: a polymer frame and grip with a squared guard, a
/// serrated steel slide, a white-dot front sight.
fn glock() -> GunModel {
    let mut parts = vec![
        // Frame and grip, in one outline.
        s(
            0.031,
            &[
                (0.052, 0.014),
                (-0.155, 0.014),
                (-0.155, -0.006),
                (-0.075, -0.012),
                (-0.07, -0.004),
                (-0.005, -0.004),
                (0.012, -0.05),
                (0.034, -0.112),
                (0.088, -0.1),
                (0.06, -0.02),
            ],
            POLYMER,
        ),
        // Slide stop, and grooves down the grip.
        b([0.003, 0.006, 0.03], [-0.0165, 0.008, -0.045], 0.0, METAL),
        b([0.0318, 0.004, 0.03], [0.0, -0.045, 0.045], -0.26, RUBBER),
        b([0.0318, 0.004, 0.03], [0.0, -0.062, 0.05], -0.26, RUBBER),
        b([0.0318, 0.004, 0.03], [0.0, -0.079, 0.055], -0.26, RUBBER),
        // The slide.
        s(
            0.032,
            &[
                (0.045, 0.014),
                (0.045, 0.058),
                (-0.15, 0.058),
                (-0.16, 0.048),
                (-0.16, 0.014),
            ],
            METAL,
        )
        .moves(Piece::Slide),
        // Ejection port on top, the barrel's end, the sights.
        b([0.014, 0.004, 0.04], [0.006, 0.057, -0.06], 0.0, STEEL).moves(Piece::Slide),
        c(0.0075, 0.012, [0.0, 0.042, -0.163], STEEL),
        b([0.005, 0.008, 0.008], [0.0, 0.062, -0.148], 0.0, METAL).moves(Piece::Slide),
        b([0.003, 0.004, 0.002], [0.0, 0.063, -0.1435], 0.0, WHITE).moves(Piece::Slide),
        b([0.022, 0.008, 0.01], [0.0, 0.062, 0.036], 0.0, METAL).moves(Piece::Slide),
        // The magazine, hidden in the grip but for its floor plate, square
        // to the grip's slanted bottom.
        s(
            0.024,
            &[
                (0.014, -0.02),
                (0.054, -0.02),
                (0.079, -0.104),
                (0.038, -0.104),
            ],
            METAL,
        )
        .moves(Piece::Mag),
        b([0.033, 0.009, 0.055], [0.0, -0.109, 0.061], -0.22, METAL).moves(Piece::Mag),
    ];
    for z in [0.0, 0.01, 0.02, 0.03] {
        parts.push(b([0.0335, 0.03, 0.004], [0.0, 0.036, z], 0.0, POLYMER).moves(Piece::Slide));
    }
    // Squared, thick, molded into the frame: from under the dust cover,
    // down, back, and up into the grip's front.
    parts.extend(guard(
        &[
            (-0.072, -0.002),
            (-0.074, -0.041),
            (-0.066, -0.05),
            (0.0, -0.05),
            (0.015, -0.041),
        ],
        (0.0085, 0.02),
        (-0.036, -0.004),
        1.0,
        POLYMER,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.042, -0.17),
        rest: Vec3::new(0.15, -0.14, -0.34),
        pivots: vec![(Piece::Mag, Vec3::new(0.0, -0.06, 0.05))],
    }
}

// ---- Shotgun --------------------------------------------------------------------

/// A pump-action hunting gun: blued steel, a ribbed wooden pump, a wooden
/// stock with a rubber pad, a brass bead.
fn shotgun() -> GunModel {
    let mut parts = vec![
        s(
            0.056,
            &[
                (0.06, -0.035),
                (0.06, 0.04),
                (0.04, 0.052),
                (-0.18, 0.052),
                (-0.18, -0.04),
                (0.03, -0.04),
            ],
            BLUED,
        ),
        b([0.004, 0.022, 0.07], [0.0275, 0.02, -0.06], 0.0, POLYMER),
        // Barrel with a brass bead, the magazine tube under it, and a clamp.
        c(0.015, 0.64, [0.0, 0.034, -0.5], BLUED),
        b([0.005, 0.007, 0.005], [0.0, 0.052, -0.81], 0.0, BRASS),
        c(0.0135, 0.5, [0.0, 0.003, -0.43], WORN),
        c(0.015, 0.016, [0.0, 0.004, -0.686], METAL),
        b([0.02, 0.05, 0.014], [0.0, 0.02, -0.66], 0.0, METAL),
        // The wooden forend slides, on two steel bars.
        s(
            0.054,
            &[
                (-0.27, -0.03),
                (-0.27, 0.022),
                (-0.46, 0.022),
                (-0.46, -0.02),
                (-0.44, -0.03),
            ],
            WOOD,
        )
        .pump(),
        b([0.004, 0.006, 0.1], [0.018, 0.0, -0.225], 0.0, STEEL).pump(),
        b([0.004, 0.006, 0.1], [-0.018, 0.0, -0.225], 0.0, STEEL).pump(),
        // A stock with a hand-filling grip, and a rubber pad.
        s(
            0.046,
            &[
                (0.06, 0.038),
                (0.42, 0.012),
                (0.42, -0.1),
                (0.24, -0.058),
                (0.165, -0.098),
                (0.125, -0.088),
                (0.1, -0.045),
                (0.06, -0.035),
            ],
            WOOD,
        ),
        b([0.048, 0.116, 0.012], [0.0, -0.044, 0.427], 0.0, RUBBER),
        // A shell, pushed up into the loading port while reloading.
        c(0.0095, 0.05, [0.0, -0.055, -0.13], RED).moves(Piece::Shell),
        c(0.0099, 0.011, [0.0, -0.055, -0.1], BRASS).moves(Piece::Shell),
        // The trigger plate along the receiver's bottom.
        b([0.03, 0.008, 0.11], [0.0, -0.042, -0.02], 0.0, BLUED),
    ];
    for z in [-0.31, -0.35, -0.39, -0.43] {
        parts.push(b([0.056, 0.034, 0.008], [0.0, -0.004, z], 0.0, DARK_WOOD).pump());
    }
    // A closed loop under the trigger plate, front to back, as on a pump
    // gun, with the stock's grip behind it.
    parts.extend(guard(
        &[
            (-0.068, -0.042),
            (-0.068, -0.08),
            (-0.06, -0.088),
            (0.012, -0.088),
            (0.026, -0.076),
            (0.026, -0.042),
        ],
        (0.0065, 0.013),
        (-0.03, -0.044),
        1.0,
        BLUED,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.034, -0.83),
        rest: Vec3::new(0.2, -0.2, -0.4),
        pivots: vec![(Piece::Shell, Vec3::new(0.0, -0.055, -0.12))],
    }
}

// ---- Sniper ---------------------------------------------------------------------

/// A telescopic sight above the action, `scale` times the usual size.
fn scope(y: f32, z: f32, scale: f32) -> Vec<Part> {
    let r = 0.0155 * scale;
    vec![
        c(r, 0.3, [0.0, y, z], METAL),
        // The objective bell and lens, and the eyepiece.
        t(r, 0.028 * scale, 0.07, [0.0, y, z - 0.185], METAL),
        c(
            0.028 * scale,
            0.05 * scale,
            [0.0, y, z - 0.22 - 0.025 * scale],
            METAL,
        ),
        c(
            0.023 * scale,
            0.004,
            [0.0, y, z - 0.222 - 0.05 * scale],
            LENS,
        ),
        t(0.022 * scale, r, 0.04, [0.0, y, z + 0.17], METAL),
        c(0.022 * scale, 0.034, [0.0, y, z + 0.207], METAL),
        // Turrets, on top and on the left.
        b(
            [0.022, 0.022, 0.022],
            [0.0, y + r + 0.008, z - 0.01],
            0.0,
            WORN,
        ),
        b([0.02, 0.022, 0.022], [-r - 0.008, y, z - 0.01], 0.0, WORN),
        // Rings, on a rail.
        b([0.024, 0.05, 0.014], [0.0, y - 0.022, z - 0.08], 0.0, METAL),
        b([0.024, 0.05, 0.014], [0.0, y - 0.022, z + 0.08], 0.0, METAL),
        b([0.02, 0.008, 0.22], [0.0, y - 0.042, z], 0.0, METAL),
    ]
}

/// A bolt-action rifle: an olive stock in one piece, a tapered barrel with a
/// brake, a folded bipod, a scope with turrets and a lens.
fn sniper() -> GunModel {
    let mut parts = vec![
        // The stock, from the forend's tip to the butt, in one piece.
        s(
            0.05,
            &[
                (-0.5, 0.0),
                (0.1, 0.0),
                (0.14, 0.035),
                (0.42, 0.035),
                (0.44, 0.02),
                (0.44, -0.11),
                (0.2, -0.07),
                (0.16, -0.075),
                (0.15, -0.14),
                (0.095, -0.145),
                (0.062, -0.062),
                (-0.44, -0.062),
                (-0.5, -0.04),
            ],
            OLIVE,
        ),
        b([0.044, 0.02, 0.16], [0.0, 0.045, 0.3], 0.0, POLYMER),
        b([0.052, 0.136, 0.014], [0.0, -0.045, 0.448], 0.0, RUBBER),
        // Action, bolt and its handle (on the right, knob down).
        c(0.021, 0.3, [0.0, 0.02, -0.02], METAL),
        c(0.014, 0.03, [0.0, 0.02, 0.145], WORN).moves(Piece::Bolt),
        b([0.05, 0.012, 0.012], [0.042, 0.01, 0.07], 0.0, STEEL)
            .roll(-0.5)
            .moves(Piece::Bolt),
        ball([0.013, 0.013, 0.013], [0.068, -0.006, 0.07], POLYMER).moves(Piece::Bolt),
        // A tapered barrel and a ported brake.
        t(0.016, 0.0105, 0.76, [0.0, 0.02, -0.55], METAL),
        b([0.03, 0.026, 0.06], [0.0, 0.02, -0.955], 0.0, METAL),
        b([0.032, 0.012, 0.01], [0.0, 0.02, -0.943], 0.0, POLYMER),
        b([0.032, 0.012, 0.01], [0.0, 0.02, -0.967], 0.0, POLYMER),
        // Box magazine, flush with a steel floor plate.
        s(
            0.036,
            &[
                (-0.09, -0.058),
                (-0.012, -0.058),
                (-0.016, -0.112),
                (-0.086, -0.112),
            ],
            METAL,
        )
        .moves(Piece::Mag),
        b([0.034, 0.006, 0.07], [0.0, -0.062, -0.051], 0.0, WORN),
        // A bipod folded under the forend.
        b([0.05, 0.016, 0.02], [0.0, -0.068, -0.45], 0.0, METAL),
        c(0.006, 0.22, [0.02, -0.074, -0.33], METAL),
        c(0.006, 0.22, [-0.02, -0.074, -0.33], METAL),
    ];
    parts.extend(scope(0.085, -0.02, 1.0));
    // From the stock's belly behind the magazine, down, back, and up into
    // the grip.
    parts.extend(guard(
        &[
            (0.0, -0.058),
            (0.0, -0.097),
            (0.008, -0.105),
            (0.06, -0.105),
            (0.082, -0.092),
        ],
        (0.0065, 0.013),
        (0.031, -0.062),
        1.0,
        METAL,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.02, -0.99),
        rest: Vec3::new(0.2, -0.2, -0.42),
        pivots: vec![
            (Piece::Bolt, Vec3::new(0.0, 0.02, 0.07)),
            (Piece::Mag, Vec3::new(0.0, -0.058, -0.05)),
        ],
    }
}

// ---- Knife ----------------------------------------------------------------------

/// A fighting knife held blade forward, grip at the origin: a clip-point
/// blade with a ground edge and a fuller, a guard, a grooved handle.
fn knife() -> GunModel {
    let mut parts = vec![
        s(
            0.005,
            &[
                (-0.055, 0.02),
                (-0.2, 0.02),
                (-0.285, 0.004),
                (-0.25, -0.004),
                (-0.055, -0.007),
            ],
            STEEL,
        ),
        s(
            0.002,
            &[
                (-0.055, -0.007),
                (-0.25, -0.004),
                (-0.285, 0.004),
                (-0.25, -0.013),
                (-0.055, -0.016),
            ],
            EDGE,
        ),
        b([0.0055, 0.005, 0.11], [0.0, 0.01, -0.13], 0.0, WORN),
        // Guard, a grooved handle, a pommel.
        b([0.012, 0.06, 0.012], [0.0, 0.0, -0.049], 0.0, METAL),
        s(
            0.026,
            &[
                (-0.043, 0.016),
                (-0.043, -0.018),
                (0.0, -0.022),
                (0.06, -0.018),
                (0.06, 0.016),
                (0.0, 0.018),
            ],
            POLYMER,
        ),
        b([0.028, 0.04, 0.014], [0.0, -0.001, 0.068], 0.0, METAL),
    ];
    for z in [-0.07, -0.082, -0.094] {
        parts.push(b([0.0055, 0.004, 0.006], [0.0, 0.021, z], 0.0, METAL));
    }
    for z in [-0.025, -0.005, 0.015, 0.035] {
        parts.push(b([0.0275, 0.036, 0.004], [0.0, -0.002, z], 0.0, WORN));
    }
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.01, -0.29),
        rest: Vec3::new(0.17, -0.17, -0.3),
        pivots: Vec::new(),
    }
}

// ---- Grenade --------------------------------------------------------------------

/// A pineapple frag held at the fingertips, fuze forward: a segmented body,
/// the fuze, its spoon lying along the top, and the pin and ring.
fn grenade() -> GunModel {
    let mut parts = vec![
        c(0.028, 0.076, [0.0, 0.0, 0.0], DRAB),
        t(0.028, 0.019, 0.012, [0.0, 0.0, -0.044], DRAB),
        t(0.019, 0.028, 0.012, [0.0, 0.0, 0.044], DRAB),
        // The fuze, and its head.
        c(0.014, 0.02, [0.0, 0.0, -0.05], WORN),
        b([0.024, 0.02, 0.018], [0.0, 0.004, -0.066], 0.0, METAL),
        // The spoon: up out of the fuze head, then along the top of the body,
        // just clear of the segments, ending in a short lip.
        s(
            0.012,
            &strap(
                &[
                    (-0.072, 0.012),
                    (-0.063, 0.026),
                    (-0.046, 0.0355),
                    (-0.02, 0.0365),
                    (0.018, 0.0365),
                    (0.034, 0.03),
                ],
                0.004,
            ),
            WORN,
        ),
        // The pin through the fuze head, and its ring on the right.
        b([0.03, 0.003, 0.003], [0.014, 0.008, -0.066], 0.0, STEEL),
    ];
    for k in 0..8 {
        // The ring at the pin's end, on the right: eight short bars.
        let a = k as f32 / 8.0 * TAU;
        let d = Vec2::from_angle(a) * 0.011;
        parts.push(b(
            [0.003, 0.0095, 0.003],
            [0.03, 0.008 + d.y, -0.066 + d.x],
            -a,
            STEEL,
        ));
    }
    // Rows of raised segments around the body.
    for row in 0..4 {
        let z = -0.03 + row as f32 * 0.02;
        for k in 0..8 {
            let a = (k as f32 + 0.5) / 8.0 * TAU;
            parts.push(
                b(
                    [0.018, 0.009, 0.016],
                    [-0.03 * a.sin(), 0.03 * a.cos(), z],
                    0.0,
                    DRAB,
                )
                .roll(a),
            );
        }
    }
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.0, -0.06),
        rest: Vec3::new(0.16, -0.15, -0.3),
        pivots: Vec::new(),
    }
}

// ---- Flintlock ------------------------------------------------------------------

/// An eighteenth-century dueling pistol: a blued eight-sided barrel, a
/// walnut stock that sweeps into the grip, a brass butt cap and furniture,
/// the lock on the right, and a ramrod.
fn flintlock() -> GunModel {
    let mut parts = vec![
        // An eight-sided barrel, tapering, with a brass band and bead.
        t(0.0145, 0.0125, 0.37, [0.0, 0.034, -0.205], BLUED),
        c(0.0155, 0.012, [0.0, 0.034, -0.384], BRASS),
        b([0.004, 0.006, 0.008], [0.0, 0.05, -0.37], 0.0, BRASS),
        b([0.02, 0.012, 0.04], [0.0, 0.042, 0.0], 0.0, BLUED),
        // The stock, from the forestock to the curved grip.
        s(
            0.03,
            &[
                (-0.33, 0.03),
                (-0.33, 0.008),
                (-0.3, 0.0),
                (-0.06, -0.006),
                (-0.02, -0.014),
                (0.03, -0.03),
                (0.06, -0.065),
                (0.085, -0.105),
                (0.125, -0.115),
                (0.138, -0.09),
                (0.108, -0.04),
                (0.072, 0.01),
                (0.04, 0.038),
                (-0.02, 0.04),
            ],
            WOOD,
        ),
        ball([0.019, 0.022, 0.024], [0.0, -0.106, 0.112], BRASS),
        // Ramrod in its brass pipes.
        c(0.0035, 0.27, [0.0, -0.008, -0.195], DARK_WOOD).moves(Piece::Ramrod),
        c(0.006, 0.02, [0.0, -0.008, -0.28], BRASS),
        c(0.006, 0.02, [0.0, -0.008, -0.12], BRASS),
        c(0.0045, 0.012, [0.0, -0.008, -0.335], BRASS).moves(Piece::Ramrod),
        // The lock, on the right: plate, pan, frizzen, and the cock holding
        // its flint.
        s(
            0.004,
            &[
                (-0.07, 0.012),
                (-0.07, 0.034),
                (0.03, 0.034),
                (0.045, 0.022),
                (0.03, 0.01),
            ],
            STEEL,
        )
        .x(0.0165),
        b([0.014, 0.008, 0.02], [0.024, 0.04, -0.03], 0.0, BRASS),
        b([0.01, 0.03, 0.006], [0.024, 0.058, -0.04], 0.25, STEEL).moves(Piece::Frizzen),
        s(
            0.006,
            &[
                (0.0, 0.03),
                (0.012, 0.03),
                (0.02, 0.06),
                (0.005, 0.085),
                (-0.012, 0.08),
                (-0.005, 0.07),
                (0.006, 0.062),
            ],
            BLUED,
        )
        .x(0.024)
        .moves(Piece::Cock),
        b([0.008, 0.01, 0.016], [0.024, 0.082, -0.012], 0.0, WORN).moves(Piece::Cock),
        b([0.006, 0.004, 0.012], [0.024, 0.08, -0.024], 0.0, FLINT).moves(Piece::Cock),
        // The side plate on the left, where the lock's screws come through.
        s(
            0.003,
            &[
                (-0.06, 0.014),
                (-0.06, 0.026),
                (0.02, 0.03),
                (0.03, 0.02),
                (0.0, 0.012),
            ],
            BRASS,
        )
        .x(-0.0165),
        // The guard's tang, running forward along the stock's belly.
        s(
            0.008,
            &[
                (-0.105, -0.002),
                (-0.044, -0.006),
                (-0.044, -0.011),
                (-0.1, -0.007),
            ],
            BRASS,
        ),
    ];
    // A slender brass guard: out of the stock's belly, round under the
    // trigger, and back up into the grip.
    parts.extend(guard(
        &[
            (-0.046, -0.005),
            (-0.035, -0.033),
            (-0.017, -0.046),
            (0.022, -0.047),
            (0.05, -0.046),
        ],
        (0.005, 0.009),
        (-0.004, -0.019),
        0.72,
        BRASS,
    ));
    GunModel {
        parts,
        muzzle: Vec3::new(0.0, 0.034, -0.395),
        rest: Vec3::new(0.15, -0.14, -0.5),
        pivots: vec![
            (Piece::Cock, Vec3::new(0.024, 0.034, 0.006)),
            (Piece::Frizzen, Vec3::new(0.024, 0.044, -0.046)),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strap_keeps_its_thickness_round_a_bend() {
        let outline = strap(&[(0.0, 0.0), (0.0, -1.0), (1.0, -1.0)], 0.2);
        assert_eq!(outline.len(), 6);
        // The corner's outer point is a mitered 0.1 out on both axes.
        let outer = outline[1];
        assert!(
            (outer.0 - 0.1).abs() < 1e-5 && (outer.1 + 0.9).abs() < 1e-5,
            "{outer:?}"
        );
    }

    #[test]
    fn the_ak_magazine_curves_forward_and_its_plate_sits_on_its_end() {
        let (mag, plate) = banana((-0.139, -0.03));
        // Its front edge ends well forward of where it starts, about 18 cm
        // down; nothing hangs much lower than that.
        let front_end = mag[mag.len() / 2 - 1];
        assert!(front_end.0 < -0.22, "{front_end:?}");
        assert!(front_end.1 < -0.17 && front_end.1 > -0.23, "{front_end:?}");
        assert!(mag.iter().all(|p| p.1 > -0.27));
        // The plate is centered on the magazine's end.
        let n = mag.len() / 2;
        let end = (
            (mag[n - 1].0 + mag[n].0) / 2.0,
            (mag[n - 1].1 + mag[n].1) / 2.0,
        );
        let mid = plate
            .iter()
            .fold((0.0, 0.0), |m, p| (m.0 + p.0 / 4.0, m.1 + p.1 / 4.0));
        assert!(
            (end.0 - mid.0).abs() < 0.004 && (end.1 - mid.1).abs() < 0.004,
            "{end:?} {mid:?}"
        );
    }
}

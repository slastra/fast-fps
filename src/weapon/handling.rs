//! How the gun in your hands moves: the kick of each shot, the way each
//! weapon is reloaded, and its moving pieces (a slide, a bolt, a pump, a
//! magazine, a flintlock's cock, frizzen and ramrod).
//!
//! Everything here is a pure function of a [`Moment`]: what the weapon is
//! doing and how far into it. `view_model.rs` builds the moment each frame
//! from the arsenal and applies the poses.

use std::f32::consts::PI;

use bevy::prelude::*;

use super::{WeaponKind, models::Piece};

/// Where the flintlock's pan is, in model space: where its spark flares.
pub const PAN: Vec3 = Vec3::new(0.024, 0.046, -0.03);

/// What a weapon is doing right now.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub kind: WeaponKind,
    /// Seconds since its last shot.
    pub since_shot: f32,
    /// How far through a reload, 0 to 1, if reloading.
    pub reload: Option<f32>,
    /// Its magazine is empty.
    pub empty: bool,
    /// How far a flintlock's spark has burned toward the powder, 0 to 1.
    pub priming: Option<f32>,
}

/// A piece's pose relative to where it sits at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: Vec3,
    pub turn: Quat,
    pub shown: bool,
}

impl Pose {
    const REST: Pose = Pose {
        offset: Vec3::ZERO,
        turn: Quat::IDENTITY,
        shown: true,
    };

    fn at(offset: Vec3) -> Self {
        Pose {
            offset,
            ..Self::REST
        }
    }

    fn turned(turn: Quat) -> Self {
        Pose { turn, ..Self::REST }
    }
}

/// 0 before `a`, 1 after `b`, eased in between.
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// 0 outside `a`..`b`, rising to 1 halfway and back.
fn pulse(t: f32, a: f32, b: f32) -> f32 {
    if t <= a || t >= b {
        0.0
    } else {
        ((t - a) / (b - a) * PI).sin()
    }
}

/// How far a reciprocating part is back, 0 to 1, `t` seconds after a shot:
/// slammed back in `back` seconds, home again `home` seconds later.
fn cycle(t: f32, back: f32, home: f32) -> f32 {
    if t < back {
        t / back
    } else {
        (1.0 - (t - back) / home).clamp(0.0, 1.0)
    }
}

/// Which way a magazine drops out of each gun, in model space.
fn mag_out(kind: WeaponKind) -> Vec3 {
    match kind {
        WeaponKind::Glock => Vec3::new(0.0, -0.94, 0.33),
        WeaponKind::Ak => Vec3::new(0.0, -0.99, -0.12),
        WeaponKind::Mp5 => Vec3::new(0.0, -0.97, -0.24),
        _ => Vec3::NEG_Y,
    }
}

/// A magazine's reload: worked loose, dropped, a new one brought up from
/// below and seated with a shove.
fn mag(kind: WeaponKind, u: f32) -> Pose {
    let out = mag_out(kind);
    let (along, shown) = if u < 0.12 {
        (0.0, true)
    } else if u < 0.2 {
        (0.04 * ramp(u, 0.12, 0.2), true)
    } else if u < 0.34 {
        // Falling, faster and faster.
        let f = (u - 0.2) / 0.14;
        (0.04 + 0.32 * f * f, true)
    } else if u < 0.42 {
        (0.4, false)
    } else if u < 0.6 {
        // The new one rises into place, slowing as it gets there.
        let f = (u - 0.42) / 0.18;
        (0.03 + 0.3 * (1.0 - f) * (1.0 - f), true)
    } else {
        (0.03 * (1.0 - ramp(u, 0.6, 0.66)), true)
    };
    // A dropped magazine tumbles a little.
    let tumble = if (0.2..0.42).contains(&u) {
        0.7 * (u - 0.2) / 0.14
    } else {
        0.0
    };
    Pose {
        offset: out * along,
        turn: Quat::from_rotation_x(tumble),
        shown,
    }
}

/// A bolt worked through: up, back, forward and down, as `t` goes 0 to 1.
fn bolt(t: f32) -> Pose {
    let lift = ramp(t, 0.0, 0.22) * (1.0 - ramp(t, 0.78, 1.0));
    let back = ramp(t, 0.25, 0.48) * (1.0 - ramp(t, 0.52, 0.75));
    Pose {
        offset: Vec3::Z * 0.085 * back,
        turn: Quat::from_rotation_z(1.1 * lift),
        shown: true,
    }
}

/// Where a moving piece of the current weapon is.
pub fn piece(piece: Piece, m: &Moment) -> Pose {
    let t = m.since_shot;
    let reload = m.reload;
    let r = reload.unwrap_or(0.0);
    match piece {
        Piece::Mag => reload.map_or(Pose::REST, |u| mag(m.kind, u)),
        Piece::Pump => {
            // Racked after each shot, and once more to finish a reload.
            let shot = pulse(t, 0.15, 0.6);
            let reloaded = pulse(r, 0.82, 0.97);
            Pose::at(Vec3::Z * 0.09 * shot.max(reloaded))
        }
        Piece::Shell => {
            // Four shells, one after another, up into the loading port.
            let Some(u) = reload.filter(|u| (0.12..0.8).contains(u)) else {
                return Pose {
                    shown: false,
                    ..Pose::REST
                };
            };
            let f = ((u - 0.12) / 0.68 * 4.0).fract();
            let rise = ramp(f, 0.0, 0.35);
            let push = ramp(f, 0.4, 0.7);
            Pose {
                offset: Vec3::new(0.0, -0.035 * (1.0 - rise) + 0.03 * push, -0.03 * push),
                turn: Quat::IDENTITY,
                shown: f < 0.72,
            }
        }
        Piece::Slide => {
            // Back with each shot; locked back on an empty magazine until
            // the reload lets it go.
            let held = m.empty && reload.is_none_or(|u| u < 0.86);
            let back = if held {
                1.0
            } else if reload.is_some() {
                1.0 - ramp(r, 0.86, 0.9)
            } else {
                cycle(t, 0.025, 0.07)
            };
            Pose::at(Vec3::Z * 0.028 * back)
        }
        Piece::Handle => match m.kind {
            // Pulled back and slapped home at the end of a reload.
            WeaponKind::Mp5 => {
                let back = ramp(r, 0.08, 0.16) * (1.0 - ramp(r, 0.8, 0.83));
                Pose::at(Vec3::new(0.0, 0.006 * back, 0.075 * back))
            }
            // Thrown back by every shot; racked to finish a reload.
            _ => {
                let rack = ramp(r, 0.76, 0.84) * (1.0 - ramp(r, 0.86, 0.89));
                let back = if reload.is_some() {
                    rack
                } else {
                    cycle(t, 0.02, 0.05)
                };
                Pose::at(Vec3::Z * 0.07 * back)
            }
        },
        Piece::Bolt => match reload {
            Some(u) => bolt(((u - 0.7) / 0.25).clamp(0.0, 1.0)),
            None => bolt(((t - 0.3) / 0.75).clamp(0.0, 1.0)),
        },
        Piece::Cock => {
            // Falls the instant the trigger is pulled and stays down until
            // the reload pulls it back to full cock.
            let fallen = match (m.priming, reload) {
                (Some(p), _) => ramp(p, 0.0, 0.12),
                (None, Some(u)) => 1.0 - ramp(u, 0.86, 0.93),
                (None, None) if m.empty => 1.0,
                _ => 0.0,
            };
            Pose::turned(Quat::from_rotation_x(-0.6 * fallen))
        }
        Piece::Frizzen => {
            // Knocked open by the flint, showing the burning pan; closed
            // again once the pan is primed.
            let open = match (m.priming, reload) {
                (Some(p), _) => ramp(p, 0.08, 0.22),
                (None, Some(u)) => 1.0 - ramp(u, 0.12, 0.18),
                (None, None) if m.empty => 1.0,
                _ => 0.0,
            };
            Pose::turned(Quat::from_rotation_x(-1.25 * open))
        }
        Piece::Ramrod => {
            let Some(u) = reload else {
                return Pose::REST;
            };
            // Drawn forward out of its pipes, lifted to the muzzle, rammed
            // home twice, withdrawn and put back.
            let out = ramp(u, 0.3, 0.42) * (1.0 - ramp(u, 0.8, 0.88));
            let up = ramp(u, 0.42, 0.48) * (1.0 - ramp(u, 0.74, 0.8));
            let ram = pulse(u, 0.5, 0.61).max(pulse(u, 0.62, 0.73));
            Pose::at(Vec3::new(0.0, 0.042 * up, -0.335 * out + 0.2 * ram))
        }
    }
}

/// How the hands hold the gun while reloading: an offset from rest (model
/// space) and a turn. Each weapon is handled its own way.
pub fn reload_hold(m: &Moment) -> (Vec3, Quat) {
    let Some(u) = m.reload else {
        return (Vec3::ZERO, Quat::IDENTITY);
    };
    let (rise, fall) = match m.kind {
        WeaponKind::Flintlock => (0.16, 0.9),
        _ => (0.12, 0.86),
    };
    let w = ramp(u, 0.0, rise) * (1.0 - ramp(u, fall, 1.0));
    match m.kind {
        // Muzzle up in front of you to load it, the lock turned toward you.
        WeaponKind::Flintlock => {
            let ram = pulse(u, 0.5, 0.61).max(pulse(u, 0.62, 0.73));
            (
                Vec3::new(-0.06, -0.15 - 0.012 * ram, -0.04) * w,
                Quat::from_rotation_x(0.8 * w)
                    * Quat::from_rotation_y(-0.65 * w)
                    * Quat::from_rotation_z(-0.25 * w),
            )
        }
        // Rolled over to bring the loading port underneath into view, a
        // nudge for each shell.
        WeaponKind::Shotgun => {
            let f = ((u - 0.12) / 0.68 * 4.0).fract();
            let shove = if (0.12..0.8).contains(&u) {
                pulse(f, 0.35, 0.7)
            } else {
                0.0
            };
            let pump = pulse(u, 0.82, 0.97);
            (
                Vec3::new(-0.06, 0.01 + 0.008 * shove, 0.02 * pump) * w,
                Quat::from_rotation_z(-0.95 * w) * Quat::from_rotation_x(0.08 * w),
            )
        }
        // A magazine gun rolled to bring the well underneath into view, a
        // jolt as the new magazine seats, and a jerk as it's charged. A bolt
        // gun rolls the other way at the end, to work the bolt on its right.
        _ => {
            let seat = pulse(u, 0.6, 0.68);
            let charge = pulse(u, 0.76, 0.9);
            // A pistol comes up higher, to bring the bottom of its grip
            // into view.
            let lift = match m.kind {
                WeaponKind::Glock => 0.09,
                WeaponKind::Sniper => 0.05,
                _ => 0.02,
            };
            let roll = match m.kind {
                WeaponKind::Glock => -0.55,
                WeaponKind::Sniper => -0.5 + 0.85 * ramp(u, 0.64, 0.72),
                _ => -0.6,
            };
            (
                Vec3::new(-0.05, lift + 0.01 * seat, 0.03 + 0.015 * charge) * w,
                Quat::from_rotation_z(roll * w) * Quat::from_rotation_x((0.08 + 0.06 * seat) * w),
            )
        }
    }
}

/// How hard a shot throws the gun: back (m), muzzle up and roll (radians).
pub fn recoil(kind: WeaponKind) -> Vec3 {
    match kind {
        WeaponKind::Ak => Vec3::new(0.032, 0.09, 0.04),
        WeaponKind::Mp5 => Vec3::new(0.02, 0.05, 0.02),
        WeaponKind::Glock => Vec3::new(0.03, 0.26, 0.05),
        WeaponKind::Shotgun => Vec3::new(0.085, 0.32, 0.07),
        WeaponKind::Sniper => Vec3::new(0.09, 0.28, 0.05),
        WeaponKind::Flintlock => Vec3::new(0.075, 0.55, 0.12),
        WeaponKind::Knife | WeaponKind::Grenade => Vec3::ZERO,
    }
}

/// The gun's recoil as a damped spring: kicked by each shot, it snaps back
/// with a slight overshoot.
#[derive(Default)]
pub struct Spring {
    /// Back, muzzle up, roll.
    pub at: Vec3,
    vel: Vec3,
}

impl Spring {
    const RATE: f32 = 19.0;
    const DAMPING: f32 = 0.5;

    /// A shot: `kick` from [`recoil`], its roll to the left or right.
    pub fn kick(&mut self, kick: Vec3, right: bool) {
        let side = if right { 1.0 } else { -1.0 };
        self.vel += Vec3::new(kick.x, kick.y, kick.z * side) * Self::RATE * 1.65;
    }

    pub fn step(&mut self, dt: f32) {
        // A few small steps, so a slow frame doesn't blow it up.
        let steps = (dt / 0.004).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let pull =
                -Self::RATE * Self::RATE * self.at - 2.0 * Self::DAMPING * Self::RATE * self.vel;
            self.vel += pull * h;
            self.at += self.vel * h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: WeaponKind) -> Moment {
        Moment {
            kind,
            since_shot: 10.0,
            reload: None,
            empty: false,
            priming: None,
        }
    }

    #[test]
    fn at_rest_every_piece_is_home() {
        for kind in WeaponKind::ALL {
            for p in [
                Piece::Pump,
                Piece::Slide,
                Piece::Handle,
                Piece::Bolt,
                Piece::Mag,
                Piece::Cock,
                Piece::Frizzen,
                Piece::Ramrod,
            ] {
                let pose = piece(p, &at(kind));
                assert!(pose.offset.length() < 1e-5, "{kind:?} {p:?} {pose:?}");
                assert!(
                    pose.turn.angle_between(Quat::IDENTITY) < 1e-4,
                    "{kind:?} {p:?}"
                );
            }
            assert!(!piece(Piece::Shell, &at(kind)).shown);
        }
    }

    #[test]
    fn a_flintlock_falls_strikes_and_is_reloaded() {
        let fl = |priming, reload, empty| Moment {
            priming,
            reload,
            empty,
            ..at(WeaponKind::Flintlock)
        };
        let angle = |p: Piece, m: Moment| piece(p, &m).turn.to_axis_angle().1;
        // The cock is down within the first part of the spark, the frizzen
        // open soon after.
        assert!(angle(Piece::Cock, fl(Some(0.15), None, false)) > 0.55);
        assert!(angle(Piece::Frizzen, fl(Some(0.3), None, false)) > 1.2);
        // After the shot both stay down until the reload.
        assert!(angle(Piece::Cock, fl(None, None, true)) > 0.55);
        // Partway through the reload the frizzen is shut, the cock still
        // down, and the ramrod out at the muzzle.
        let mid = fl(None, Some(0.55), true);
        assert!(angle(Piece::Frizzen, mid) < 1e-3);
        assert!(angle(Piece::Cock, mid) > 0.55);
        assert!(piece(Piece::Ramrod, &mid).offset.y > 0.04);
        // At the end, cocked and the rod home.
        let done = fl(None, Some(0.99), true);
        assert!(angle(Piece::Cock, done) < 1e-3);
        assert!(piece(Piece::Ramrod, &done).offset.length() < 1e-4);
    }

    #[test]
    fn a_magazine_leaves_and_comes_back() {
        let r = |u| {
            piece(
                Piece::Mag,
                &Moment {
                    reload: Some(u),
                    ..at(WeaponKind::Ak)
                },
            )
        };
        assert!(r(0.3).offset.length() > 0.1);
        assert!(!r(0.38).shown);
        assert!(r(0.99).offset.length() < 1e-4 && r(0.99).shown);
    }

    #[test]
    fn the_spring_settles() {
        let mut s = Spring::default();
        s.kick(recoil(WeaponKind::Flintlock), true);
        let mut peak = 0.0f32;
        for _ in 0..30 {
            s.step(1.0 / 60.0);
            peak = peak.max(s.at.y);
        }
        assert!(peak > 0.3 && peak < 0.9, "{peak}");
        assert!(s.at.length() < 0.02, "{:?}", s.at);
    }
}

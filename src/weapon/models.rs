//! The kit weapon models are built from (guns, the knife, the grenade, the
//! flintlock): boxes, tubes, balls and outlines drawn from the side and
//! extruded. `armory.rs` has the models themselves.
//!
//! Model space is meters at full size, -Z forward, origin near the trigger.
//! The same model is used for the first-person view model (scaled toward the
//! eye), the gun other players see in your hands, the HUD icon and the
//! picture on a card. A gun's parts are merged into one mesh (two, if
//! something on it moves), so detail costs triangles, not entities.

use std::{marker::PhantomData, sync::LazyLock};

use bevy::{asset::uuid::Uuid, prelude::*};
use rand::{SeedableRng, rngs::StdRng};

use super::{WeaponKind, armory};
use crate::lowpoly;

#[derive(Clone)]
enum Shape {
    Box(Vec3),
    /// Radius at the back and at the front, length along Z, flat sides.
    Tube(f32, f32, f32, u32),
    /// An outline from the side, as (z, y) points, and its width across.
    Slab(Vec<Vec2>, f32),
    /// Radii along x, y and z.
    Ball(Vec3),
}

/// A piece of a gun that moves on its own in the hands: the view model
/// animates each about its pivot (`GunModel::pivots`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    /// The shotgun's forend, sliding back and forward after a shot.
    Pump,
    /// A pistol's slide, back with each shot.
    Slide,
    /// A charging or cocking handle.
    Handle,
    /// A bolt-action's bolt and handle.
    Bolt,
    /// A detachable magazine, dropped and replaced on a reload.
    Mag,
    /// A shell being loaded. Only seen while reloading.
    Shell,
    /// A flintlock's cock, holding the flint: it falls when the trigger is
    /// pulled.
    Cock,
    /// The steel the flint strikes, which flips open to show the pan.
    Frizzen,
    /// The rod that rams a ball down a muzzle-loader's barrel.
    Ramrod,
}

impl Piece {
    /// Not part of the gun at rest, so left out of pictures and bodies.
    pub fn stowed(self) -> bool {
        self == Piece::Shell
    }
}

#[derive(Clone)]
pub struct Part {
    shape: Shape,
    at: Vec3,
    /// Turned about x (nose up or down), then about z (rolled).
    tilt: f32,
    roll: f32,
    color: Color,
    /// Moves on its own, if it does.
    moves: Option<Piece>,
}

impl Part {
    /// Moves with the pump.
    pub fn pump(self) -> Self {
        self.moves(Piece::Pump)
    }

    /// Moves as `piece`.
    pub fn moves(mut self, piece: Piece) -> Self {
        self.moves = Some(piece);
        self
    }

    /// Moved sideways (x is the gun's right).
    pub fn x(mut self, x: f32) -> Self {
        self.at.x += x;
        self
    }

    /// Rolled about the barrel's axis, radians.
    pub fn roll(mut self, roll: f32) -> Self {
        self.roll = roll;
        self
    }
}

fn part(shape: Shape, at: [f32; 3], tilt: f32, color: Color) -> Part {
    Part {
        shape,
        at: Vec3::from(at),
        tilt,
        roll: 0.0,
        color,
        moves: None,
    }
}

/// A box of `size` at `at`, tilted nose-up by `tilt` radians.
pub fn b(size: [f32; 3], at: [f32; 3], tilt: f32, color: Color) -> Part {
    part(Shape::Box(Vec3::from(size)), at, tilt, color)
}

/// A cylinder along the barrel's axis.
pub fn c(radius: f32, length: f32, at: [f32; 3], color: Color) -> Part {
    part(Shape::Tube(radius, radius, length, 8), at, 0.0, color)
}

/// A tube that tapers from `back` radius to `front` radius.
pub fn t(back: f32, front: f32, length: f32, at: [f32; 3], color: Color) -> Part {
    part(Shape::Tube(back, front, length, 8), at, 0.0, color)
}

/// An outline drawn from the side as (z, y) points, `width` across.
pub fn s(width: f32, outline: &[(f32, f32)], color: Color) -> Part {
    let outline = outline.iter().map(|&(z, y)| Vec2::new(z, y)).collect();
    part(Shape::Slab(outline, width), [0.0; 3], 0.0, color)
}

/// A faceted ball with these radii along x, y and z.
pub fn ball(radii: [f32; 3], at: [f32; 3], color: Color) -> Part {
    part(Shape::Ball(Vec3::from(radii)), at, 0.0, color)
}

pub struct GunModel {
    pub parts: Vec<Part>,
    /// Muzzle position in model space.
    pub muzzle: Vec3,
    /// Where the view model rests relative to the eye, before scaling.
    pub rest: Vec3,
    /// What each moving piece turns about, in model space. A piece that
    /// only slides needn't have one.
    pub pivots: Vec<(Piece, Vec3)>,
}

impl GunModel {
    pub fn pivot(&self, piece: Piece) -> Vec3 {
        self.pivots
            .iter()
            .find(|(p, _)| *p == piece)
            .map_or(Vec3::ZERO, |(_, at)| *at)
    }
}

/// A model's meshes: everything that stays put, in model space, and each
/// moving piece, around its pivot.
pub struct Built {
    pub body: Mesh,
    pub moving: Vec<Moving>,
}

pub struct Moving {
    pub piece: Piece,
    /// Where the piece's origin sits in model space.
    pub pivot: Vec3,
    pub mesh: Mesh,
}

impl Built {
    /// One mesh of the gun at rest, for a gun that doesn't move its parts.
    pub fn whole(self) -> Mesh {
        let pieces = self
            .moving
            .into_iter()
            .filter(|m| !m.piece.stowed())
            .map(|m| m.mesh.transformed_by(Transform::from_translation(m.pivot)));
        lowpoly::merge(std::iter::once(self.body).chain(pieces))
    }
}

static MODELS: LazyLock<Vec<GunModel>> =
    LazyLock::new(|| WeaponKind::ALL.into_iter().map(armory::model).collect());

/// The model of `kind`.
pub fn model(kind: WeaponKind) -> &'static GunModel {
    &MODELS[kind.index()]
}

/// A weapon's full-size model as one mesh, shared by every body that carries
/// or drops one. [`store_meshes`] puts it there at startup, so spawning a gun
/// costs a handle, not a build.
pub fn mesh(kind: WeaponKind) -> Handle<Mesh> {
    const FIRST: u128 = 0x9a3c_51e0_7d24_4b8e_a6f1_0c5d_2e71_0000;
    Handle::Uuid(Uuid::from_u128(FIRST + kind.index() as u128), PhantomData)
}

pub(super) fn store_meshes(mut meshes: ResMut<Assets<Mesh>>) {
    let mut rng = StdRng::seed_from_u64(7);
    for kind in WeaponKind::ALL {
        let whole = build(model(kind), &mut rng).whole();
        meshes
            .insert(mesh(kind).id(), whole)
            .expect("a fixed handle is always free");
    }
}

/// Faceted meshes for a gun, each face its own shade and the beveled edges
/// lighter, as if worn.
pub fn build(model: &GunModel, rng: &mut StdRng) -> Built {
    let mut body = Vec::new();
    let mut moving: Vec<(Piece, Vec<Mesh>)> = Vec::new();
    for part in &model.parts {
        let edges = |mesh: Mesh, flat: fn(Vec3) -> bool, rng: &mut StdRng| {
            lowpoly::facet_with(mesh, rng, |_, normal, rng| {
                let mut c = lowpoly::shade(part.color, 0.1, rng);
                if !flat(normal) {
                    for v in &mut c[..3] {
                        *v *= 1.22;
                    }
                }
                c
            })
        };
        let mesh = match &part.shape {
            Shape::Box(size) => lowpoly::block(*size, part.color, 0.1, rng),
            Shape::Tube(back, front, length, sides) => lowpoly::facet(
                lowpoly::tube(*back, *front, *length, *sides),
                part.color,
                0.1,
                rng,
            ),
            Shape::Slab(outline, width) => {
                let bevel = (width * 0.12).clamp(0.0015, 0.006);
                // Flat: the two sides, and the wall around the outline.
                edges(
                    lowpoly::slab(outline, *width, bevel),
                    |n| n.x.abs() > 0.95 || n.x.abs() < 0.05,
                    rng,
                )
            }
            Shape::Ball(radii) => lowpoly::facet(
                Sphere::new(1.0)
                    .mesh()
                    .ico(1)
                    .expect("a small ball")
                    .scaled_by(*radii),
                part.color,
                0.12,
                rng,
            ),
        };
        let placed = mesh
            .transformed_by(Transform::from_translation(part.at).with_rotation(
                Quat::from_rotation_z(part.roll) * Quat::from_rotation_x(part.tilt),
            ));
        match part.moves {
            Some(piece) => match moving.iter_mut().find(|(p, _)| *p == piece) {
                Some((_, meshes)) => meshes.push(placed),
                None => moving.push((piece, vec![placed])),
            },
            None => body.push(placed),
        }
    }
    Built {
        body: lowpoly::merge(body),
        moving: moving
            .into_iter()
            .map(|(piece, meshes)| {
                let pivot = model.pivot(piece);
                Moving {
                    piece,
                    pivot,
                    mesh: lowpoly::merge(meshes)
                        .transformed_by(Transform::from_translation(-pivot)),
                }
            })
            .collect(),
    }
}

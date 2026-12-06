//! Gun models: the parts of each (from the shape kit, `kit.rs`), where its
//! muzzle is and where it rests in the hands, and which parts move on their
//! own (a slide, a bolt, a magazine). `armory.rs` has the models themselves.
//!
//! Model space is meters at full size, -Z forward, origin near the trigger.
//! The same model is used for the first-person view model (scaled toward the
//! eye), the gun other players see in your hands, the HUD icon and the
//! picture on a card. A gun's parts are merged into one mesh, plus one for
//! each piece that moves, so detail costs triangles, not entities.

use std::{marker::PhantomData, sync::LazyLock};

use bevy::{asset::uuid::Uuid, prelude::*};
use rand::{SeedableRng, rngs::StdRng};

use super::{WeaponKind, armory};
use crate::{
    kit::{self, Part},
    lowpoly,
};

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
    const ALL: [Piece; 9] = [
        Piece::Pump,
        Piece::Slide,
        Piece::Handle,
        Piece::Bolt,
        Piece::Mag,
        Piece::Shell,
        Piece::Cock,
        Piece::Frizzen,
        Piece::Ramrod,
    ];

    /// Its tag on a kit part (0 is none).
    fn tag(self) -> u8 {
        Self::ALL
            .iter()
            .position(|p| *p == self)
            .map_or(0, |i| i as u8 + 1)
    }

    fn from_tag(tag: u8) -> Option<Piece> {
        tag.checked_sub(1)
            .and_then(|i| Self::ALL.get(i as usize).copied())
    }

    /// Not part of the gun at rest, so left out of pictures and bodies.
    pub fn stowed(self) -> bool {
        self == Piece::Shell
    }
}

/// Marking a gun's parts that move.
pub trait Moves {
    /// Moves with the pump.
    fn pump(self) -> Self;
    /// Moves as `piece`.
    fn moves(self, piece: Piece) -> Self;
}

impl Moves for Part {
    fn pump(self) -> Self {
        self.moves(Piece::Pump)
    }

    fn moves(self, piece: Piece) -> Self {
        self.tagged(piece.tag())
    }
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

/// A gun's meshes: the body, and each piece that moves around its pivot.
pub fn build(model: &GunModel, rng: &mut StdRng) -> Built {
    let mut body = Vec::new();
    let mut moving: Vec<(Piece, Vec<Mesh>)> = Vec::new();
    for part in &model.parts {
        let placed = kit::mesh(part, rng);
        match Piece::from_tag(part.tag) {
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

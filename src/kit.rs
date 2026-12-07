//! The shape kit things are modeled from in code: the guns
//! (`weapon/armory.rs`) and the horde (`survival/forms.rs`). Boxes, tubes,
//! balls, and outlines drawn from the side or the front and given a
//! thickness. Each is faceted, every face its own shade, and an outline's
//! beveled edges come out a little lighter, as if worn.
//!
//! A model is a list of parts merged into one mesh, so detail costs
//! triangles, not entities. Its colors are in the mesh (vertex colors), so
//! one plain material draws all of it.

use std::sync::Arc;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use rand::rngs::StdRng;

use crate::lowpoly;

#[derive(Clone, Debug)]
enum Shape {
    Box(Vec3),
    /// Radius at the back and at the front, length along Z, flat sides.
    Tube(f32, f32, f32, u32),
    /// An outline from the side, as (z, y) points, and its width across.
    Slab(Vec<Vec2>, f32),
    /// Radii along x, y and z.
    Ball(Vec3),
    /// Cross-sections up y, and how many sides each has.
    Loft(Vec<lowpoly::Ring>, u32),
    /// Triangles modeled elsewhere (`avatar/model.rs`), in place.
    Tris(Arc<[[Vec3; 3]]>),
}

#[derive(Clone, Debug)]
pub struct Part {
    shape: Shape,
    at: Vec3,
    /// Turned about x (nose up or down), then about z (rolled), then about y.
    tilt: f32,
    roll: f32,
    yaw: f32,
    color: Color,
    /// A model's own grouping (a gun's moving pieces); 0 for none.
    pub tag: u8,
}

impl Part {
    /// Moved sideways (x is the model's right).
    pub fn x(mut self, x: f32) -> Self {
        self.at.x += x;
        self
    }

    /// Rolled about the z axis (a gun's barrel), radians.
    pub fn roll(mut self, roll: f32) -> Self {
        self.roll = roll;
        self
    }

    /// Tagged for the model's own use.
    pub fn tagged(mut self, tag: u8) -> Self {
        self.tag = tag;
        self
    }
}

fn part(shape: Shape, at: [f32; 3], tilt: f32, color: Color) -> Part {
    Part {
        shape,
        at: Vec3::from(at),
        tilt,
        roll: 0.0,
        yaw: 0.0,
        color,
        tag: 0,
    }
}

/// A box of `size` at `at`, tilted nose-up by `tilt` radians.
pub fn b(size: [f32; 3], at: [f32; 3], tilt: f32, color: Color) -> Part {
    part(Shape::Box(Vec3::from(size)), at, tilt, color)
}

/// A cylinder along the z axis, eight-sided.
pub fn c(radius: f32, length: f32, at: [f32; 3], color: Color) -> Part {
    part(Shape::Tube(radius, radius, length, 8), at, 0.0, color)
}

/// A tube along z that tapers from `back` (+z) radius to `front` radius.
pub fn t(back: f32, front: f32, length: f32, at: [f32; 3], color: Color) -> Part {
    part(Shape::Tube(back, front, length, 8), at, 0.0, color)
}

/// An outline drawn from the side as (z, y) points, `width` across x.
pub fn s(width: f32, outline: &[(f32, f32)], color: Color) -> Part {
    let outline = outline.iter().map(|&(z, y)| Vec2::new(z, y)).collect();
    part(Shape::Slab(outline, width), [0.0; 3], 0.0, color)
}

/// A faceted ball with these radii along x, y and z.
pub fn ball(radii: [f32; 3], at: [f32; 3], color: Color) -> Part {
    part(Shape::Ball(Vec3::from(radii)), at, 0.0, color)
}

/// A body through these cross-sections, bottom to top, each
/// `[y, half-width, forward, back]`: a trunk, a limb (`lowpoly::loft`).
pub fn loft(rings: &[[f32; 4]], sides: u32, color: Color) -> Part {
    let rings = rings
        .iter()
        .map(|&[y, half, front, back]| lowpoly::Ring {
            y,
            half,
            front,
            back,
        })
        .collect();
    part(Shape::Loft(rings, sides.max(3)), [0.0; 3], 0.0, color)
}

/// Triangles modeled elsewhere, in place: a piece of a body made in Blender
/// (`avatar/model.rs`).
pub fn tris(tris: Arc<[[Vec3; 3]]>, color: Color) -> Part {
    part(Shape::Tris(tris), [0.0; 3], 0.0, color)
}

/// One part's faceted mesh, in place.
pub fn mesh(part: &Part, rng: &mut StdRng) -> Mesh {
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
            // Flat: the two sides, and the wall around the outline. The
            // bevels between catch the light.
            let flat = |n: Vec3| n.x.abs() > 0.95 || n.x.abs() < 0.05;
            lowpoly::facet_with(
                lowpoly::slab(outline, *width, bevel),
                rng,
                |_, normal, rng| {
                    let mut c = lowpoly::shade(part.color, 0.1, rng);
                    if !flat(normal) {
                        for v in &mut c[..3] {
                            *v *= 1.22;
                        }
                    }
                    c
                },
            )
        }
        Shape::Loft(rings, sides) => {
            lowpoly::facet(lowpoly::loft(rings, *sides), part.color, 0.08, rng)
        }
        Shape::Tris(tris) => {
            let positions: Vec<[f32; 3]> = tris.iter().flatten().map(|v| v.to_array()).collect();
            let mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            lowpoly::facet(mesh, part.color, 0.08, rng)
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
    let turn = Quat::from_rotation_y(part.yaw)
        * Quat::from_rotation_z(part.roll)
        * Quat::from_rotation_x(part.tilt);
    mesh.transformed_by(Transform::from_translation(part.at).with_rotation(turn))
}

/// All of `parts` as one mesh.
pub fn merge(parts: &[Part], rng: &mut StdRng) -> Mesh {
    lowpoly::merge(parts.iter().map(|p| mesh(p, rng)))
}

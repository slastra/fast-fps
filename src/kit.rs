//! The shape kit things are modeled from in code: the guns
//! (`weapon/armory.rs`) and the horde (`survival/forms.rs`). Boxes, tubes,
//! balls, and outlines drawn from the side or the front and given a
//! thickness. Each is faceted, every face its own shade, and an outline's
//! beveled edges come out a little lighter, as if worn.
//!
//! A model is a list of parts merged into one mesh, so detail costs
//! triangles, not entities. Its colors are in the mesh (vertex colors), so
//! one plain material draws all of it.

use bevy::prelude::*;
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

    /// Moved by `by`.
    pub fn at(mut self, by: [f32; 3]) -> Self {
        self.at += Vec3::from(by);
        self
    }

    /// Rolled about the z axis (a gun's barrel), radians.
    pub fn roll(mut self, roll: f32) -> Self {
        self.roll = roll;
        self
    }

    /// Tilted about the x axis, nose up, radians.
    pub fn tilt(mut self, tilt: f32) -> Self {
        self.tilt = tilt;
        self
    }

    /// Turned about the y axis, radians, after its tilt and roll.
    pub fn yaw(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }

    /// A tube with this many flat sides (8 unless said).
    pub fn sides(mut self, n: u32) -> Self {
        if let Shape::Tube(back, front, length, _) = self.shape {
            self.shape = Shape::Tube(back, front, length, n.max(3));
        }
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

/// A tube standing up along y, from `bottom` radius to `top`, its middle at
/// `at`: a limb, a neck.
pub fn up(bottom: f32, top: f32, length: f32, at: [f32; 3], color: Color) -> Part {
    // A tube along z, turned so its back (+z) end points down.
    t(bottom, top, length, at, color).tilt(std::f32::consts::FRAC_PI_2)
}

/// An outline drawn from the side as (z, y) points, `width` across x.
pub fn s(width: f32, outline: &[(f32, f32)], color: Color) -> Part {
    let outline = outline.iter().map(|&(z, y)| Vec2::new(z, y)).collect();
    part(Shape::Slab(outline, width), [0.0; 3], 0.0, color)
}

/// An outline drawn from the front as (x, y) points, `depth` along z: a
/// shirt's ragged hem, an apron, a strap.
pub fn f(depth: f32, outline: &[(f32, f32)], color: Color) -> Part {
    // A side outline turned a quarter about y: its z becomes -x.
    let outline: Vec<(f32, f32)> = outline.iter().map(|&(x, y)| (-x, y)).collect();
    s(depth, &outline, color).yaw(-std::f32::consts::FRAC_PI_2)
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

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;

    fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
        lowpoly::positions(mesh)
            .into_iter()
            .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
    }

    #[test]
    fn a_front_outline_lies_across_x_and_is_thin_in_z() {
        let mut rng = StdRng::seed_from_u64(1);
        let hem = f(
            0.02,
            &[(-0.3, 0.0), (0.3, 0.0), (0.3, 0.5), (-0.3, 0.5)],
            Color::WHITE,
        );
        let (lo, hi) = bounds(&mesh(&hem, &mut rng));
        assert!(
            (lo.x + 0.3).abs() < 0.01 && (hi.x - 0.3).abs() < 0.01,
            "{lo} {hi}"
        );
        assert!(hi.z - lo.z < 0.025, "{lo} {hi}");
    }

    #[test]
    fn an_upright_tube_stands_along_y_wider_at_the_bottom() {
        let mut rng = StdRng::seed_from_u64(1);
        let leg = up(0.1, 0.05, 0.6, [0.0, 0.0, 0.0], Color::WHITE);
        let m = mesh(&leg, &mut rng);
        let (lo, hi) = bounds(&m);
        assert!((hi.y - lo.y - 0.6).abs() < 0.01, "{lo} {hi}");
        let width_at = |y: f32| {
            lowpoly::positions(&m)
                .into_iter()
                .filter(|p| (p.y - y).abs() < 0.01)
                .map(|p| p.x.abs())
                .fold(0.0, f32::max)
        };
        assert!(width_at(lo.y) > width_at(hi.y) * 1.5);
    }
}

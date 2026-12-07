//! `fit <zombie> [view ...] [pose] [phase]`: how closely a zombie's outline
//! matches its concept sheet, as numbers rather than a judgment by eye.
//!
//! The posed model is flattened straight on from each view (no GPU: its
//! triangles are filled into a grid) and laid over the sheet's outline for
//! that view, `art/ref/<zombie>_<view>.png`, which `scripts/ref-masks.py`
//! cuts out of `art/concepts/<zombie>.jpg`. Both are scaled to the same
//! height and lined up on their centers of mass, so the score is about shape
//! and proportion, not size or placement.
//!
//! A zombie favors a side at random in the game (which way it lists and its
//! head lolls), so both are tried and the one closer to the sheet is kept.
//!
//! For each view it prints the overlap (intersection over union, 1 is a
//! perfect match), the overlap in the top, middle and bottom thirds (head and
//! shoulders, arms and hips, legs), and how much wider or narrower the model
//! is. They go into the probe too, as `fit_<view>`, `fit_<view>_top` and so
//! on, `fit` for the mean, and `fit_height` for how tall the posed body is
//! (meters, to check it against its hitbox), so a script can hold a floor
//! under each:
//!
//! ```text
//! fit walker front left back
//! assert fit_front >= 0.80
//! ```
//!
//! The picture of it, `fit_<zombie>.png` (`fit_<zombie>_<pose>_<phase>.png`
//! for another pose), goes where screenshots go:
//! yellow where both are, red where only the sheet is (the model is missing
//! something), green where only the model is (it has something extra).
//!
//! `gait <zombie> [field value ...]` changes how a kind carries itself
//! (`Gait`, in `avatar/anim.rs`: `lean 0.4 squat 0.2`) until the game
//! restarts, and prints it, so one script can try a row of values with `fit`
//! after each. The ones that win go into `survival/looks.rs`.

use bevy::prelude::*;

use super::{probe::Probe, shot_path, showgun};
use crate::{
    avatar::mob::MobLooks,
    console::{ConsoleAppExt, ConsoleCommand, Print},
    lowpoly, platform,
};

/// Rows both outlines are scaled to before they are compared.
const HEIGHT: usize = 300;
/// Views compared when none are named: the ones a sheet draws flat on.
const VIEWS: [&str; 3] = ["front", "left", "back"];

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (gait, fit).chain())
        .console_command(
            "fit",
            "<zombie> [front|left|right|back|three ...] [pose] [phase]",
            "score a zombie's outline against its concept sheet",
        )
        .console_command(
            "gait",
            "<zombie> [field value ...]",
            "change how a kind of zombie carries itself, to tune it with fit",
        );
}

fn gait(
    mut cmds: MessageReader<ConsoleCommand>,
    mut looks: ResMut<MobLooks>,
    mut print: MessageWriter<Print>,
) {
    for cmd in cmds.read().filter(|c| c.name == "gait") {
        let name = cmd.arg(0).unwrap_or_default();
        let Some(look) = showgun::zombie_kind(name).and_then(|(kind, _)| looks.get_mut(kind))
        else {
            print.write(Print::error(format!("no zombie called '{name}'")));
            continue;
        };
        let g = &mut look.gait;
        for pair in cmd.args[1..].chunks(2) {
            let [field, value] = pair else {
                print.write(Print::error("gait: give each field a value"));
                break;
            };
            let slot = match field.as_str() {
                "shamble" => &mut g.shamble,
                "lean" => &mut g.lean,
                "stomp" => &mut g.stomp,
                "squat" => &mut g.squat,
                "stance" => &mut g.stance,
                "stride" => &mut g.stride,
                "splay" => &mut g.splay,
                "reach_low" => &mut g.reach_low,
                "reach_short" => &mut g.reach_short,
                "reach_wide" => &mut g.reach_wide,
                "club" => &mut g.club,
                "plod" => &mut g.plod,
                _ => {
                    print.write(Print::error(format!("gait has no '{field}'")));
                    break;
                }
            };
            match value.parse() {
                Ok(v) => *slot = v,
                Err(_) => {
                    print.write(Print::error(format!(
                        "gait {field}: '{value}' isn't a number"
                    )));
                    break;
                }
            }
        }
        print.write(Print(format!("gait {name}: {g:?}")));
    }
}

fn fit(
    mut cmds: MessageReader<ConsoleCommand>,
    looks: Res<MobLooks>,
    mut probe: ResMut<Probe>,
    mut print: MessageWriter<Print>,
) {
    for cmd in cmds.read().filter(|c| c.name == "fit") {
        let Some(kind) = cmd.arg(0) else {
            print.write(Print::error(
                "usage: fit <zombie> [view ...] [pose] [phase]",
            ));
            continue;
        };
        let rest = &cmd.args[1..];
        let mut views: Vec<&str> = rest
            .iter()
            .map(String::as_str)
            .take_while(|a| showgun::view_turn(a).is_some())
            .collect();
        let pose = rest.get(views.len()).map_or("stand", String::as_str);
        let phase = rest.get(views.len() + 1).map(String::as_str);
        if views.is_empty() {
            views = VIEWS.to_vec();
        }
        let mut sheets = Vec::new();
        for view in &views {
            let path = format!("art/ref/{kind}_{view}.png");
            match platform::read_file(&path).and_then(|b| Mask::from_png(&b)) {
                Ok(mask) => sheets.push((*view, mask)),
                Err(e) => {
                    print.write(Print::error(format!(
                        "{e} (cut it with scripts/ref-masks.py)"
                    )));
                }
            }
        }
        let mut best: Option<(f32, Vec<(&str, Score, Panel)>)> = None;
        let mut tall = 0.0_f32;
        for side in [1.0, -1.0] {
            let mesh = match showgun::zombie(&looks, kind, pose, phase, side) {
                Ok(mesh) => mesh,
                Err(e) => {
                    print.write(Print::error(e));
                    break;
                }
            };
            let triangles = triangles(&mesh);
            // Feet to the top of the head (or whatever is highest), to keep
            // a body inside its hitbox: 1.8 m standing, 1.34 m crouched.
            let ys = triangles.iter().flatten().map(|p| p.y);
            tall = ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min);
            let results: Vec<_> = sheets
                .iter()
                .map(|(view, sheet)| {
                    let turn = showgun::view_turn(view).unwrap_or_default();
                    let model = Mask::of_triangles(&flatten(&triangles, turn), HEIGHT);
                    let (score, panel) = compare(&model, sheet);
                    (*view, score, panel)
                })
                .collect();
            let mean =
                results.iter().map(|r| r.1.overlap).sum::<f32>() / results.len().max(1) as f32;
            if best.as_ref().is_none_or(|(b, _)| mean > *b) {
                best = Some((mean, results));
            }
        }
        let Some((mean, results)) = best else {
            continue;
        };
        let mut panels = Vec::new();
        for (view, score, panel) in results {
            print.write(Print(format!("fit {kind} {view}: {score}")));
            probe.set(&format!("fit_{view}"), round(score.overlap));
            for (band, value) in ["top", "middle", "bottom"].iter().zip(score.bands) {
                probe.set(&format!("fit_{view}_{band}"), round(value));
            }
            probe.set(&format!("fit_{view}_width"), round(score.width));
            panels.push(panel);
        }
        if panels.is_empty() {
            continue;
        }
        probe.set("fit", round(mean));
        probe.set("fit_height", round(tall));
        let name = match (pose, phase) {
            ("stand", None) => format!("fit_{kind}"),
            (pose, None) => format!("fit_{kind}_{pose}"),
            (pose, Some(phase)) => format!("fit_{kind}_{pose}_{phase}"),
        };
        let path = shot_path(&name);
        match side_by_side(&panels).and_then(|png| platform::write_file(&path, &png)) {
            Ok(()) => print.write(Print(format!(
                "fit {kind}: {mean:.3} mean, {tall:.2} m tall -> {} (yellow both, red sheet only, green model only)",
                path.display()
            ))),
            Err(e) => print.write(Print::error(e)),
        };
    }
}

fn round(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

/// A mesh's triangles, indexed or not.
fn triangles(mesh: &Mesh) -> Vec<[Vec3; 3]> {
    let p = lowpoly::positions(mesh);
    let corners: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..p.len()).collect(),
    };
    corners
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| p[i]))
        .collect()
}

/// Triangles turned to show `view` and flattened as the inspector's camera
/// sees them: +z to the right, +y up.
fn flatten(triangles: &[[Vec3; 3]], turn: Quat) -> Vec<[Vec2; 3]> {
    triangles
        .iter()
        .map(|t| {
            t.map(|p| {
                let p = turn * p;
                Vec2::new(p.z, p.y)
            })
        })
        .collect()
}

/// An outline: which pixels of a grid are inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Mask {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            on: vec![false; w * h],
        }
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.on[y * self.w + x]
    }

    /// A black-and-white picture: anything brighter than half is inside.
    fn from_png(bytes: &[u8]) -> Result<Self, String> {
        let img = image::load_from_memory(bytes)
            .map_err(|e| e.to_string())?
            .to_luma8();
        Ok(Self {
            w: img.width() as usize,
            h: img.height() as usize,
            on: img.pixels().map(|p| p.0[0] > 127).collect(),
        })
    }

    /// Flat triangles filled into a grid `height` pixels tall, as wide as
    /// their outline needs.
    fn of_triangles(triangles: &[[Vec2; 3]], height: usize) -> Self {
        let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
        for p in triangles.iter().flatten() {
            low = low.min(*p);
            high = high.max(*p);
        }
        if triangles.is_empty() || high.y <= low.y {
            return Self::new(1, 1);
        }
        let scale = height as f32 / (high.y - low.y);
        let w = (((high.x - low.x) * scale).ceil() as usize).max(1);
        let mut mask = Self::new(w, height);
        for t in triangles {
            let t = t.map(|p| Vec2::new(p.x - low.x, high.y - p.y) * scale);
            let edge = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
            let area = edge(t[0], t[1], t[2]);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = t[0].min(t[1]).min(t[2]);
            let hi = t[0].max(t[1]).max(t[2]);
            let (x0, y0) = (
                lo.x.floor().max(0.0) as usize,
                lo.y.floor().max(0.0) as usize,
            );
            let (x1, y1) = (
                (hi.x.ceil() as usize).min(w),
                (hi.y.ceil() as usize).min(height),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let e = [
                        edge(t[1], t[2], p),
                        edge(t[2], t[0], p),
                        edge(t[0], t[1], p),
                    ];
                    if e.iter().all(|&e| e * area.signum() >= 0.0) {
                        mask.on[y * w + x] = true;
                    }
                }
            }
        }
        mask
    }

    /// Cut down to the outline's bounding box.
    fn cropped(&self) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 == 0 {
            return Self::new(1, 1);
        }
        let mut out = Self::new(x1 - x0, y1 - y0);
        for y in y0..y1 {
            for x in x0..x1 {
                out.on[(y - y0) * out.w + (x - x0)] = self.get(x, y);
            }
        }
        out
    }

    /// Scaled (nearest pixel) to `height` rows, keeping its proportions.
    fn scaled(&self, height: usize) -> Self {
        let scale = height as f32 / self.h as f32;
        let w = ((self.w as f32 * scale).round() as usize).max(1);
        let mut out = Self::new(w, height);
        for y in 0..height {
            let sy = ((y as f32 + 0.5) / scale) as usize;
            for x in 0..w {
                let sx = ((x as f32 + 0.5) / scale) as usize;
                out.on[y * w + x] = self.get(sx.min(self.w - 1), sy.min(self.h - 1));
            }
        }
        out
    }

    /// The mean column of what is inside.
    fn center(&self) -> f32 {
        let (mut sum, mut n) = (0.0, 0.0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    sum += x as f32 + 0.5;
                    n += 1.0;
                }
            }
        }
        if n > 0.0 {
            sum / n
        } else {
            self.w as f32 / 2.0
        }
    }
}

/// How well a model's outline matches a sheet's.
#[derive(Clone, Copy, Debug)]
pub struct Score {
    /// Intersection over union, 0 to 1.
    pub overlap: f32,
    /// The same for the top, middle and bottom thirds.
    pub bands: [f32; 3],
    /// How much wider (+) or narrower (-) the model is for its height.
    pub width: f32,
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [top, middle, bottom] = self.bands;
        write!(
            f,
            "overlap {:.3} (top {top:.2}, middle {middle:.2}, bottom {bottom:.2}), width {:+.0}%",
            self.overlap,
            self.width * 100.0
        )
    }
}

/// A picture of a comparison, one RGBA pixel per cell.
pub struct Panel {
    w: usize,
    h: usize,
    rgba: Vec<[u8; 4]>,
}

const BOTH: [u8; 4] = [235, 200, 60, 255];
const SHEET_ONLY: [u8; 4] = [215, 60, 55, 255];
const MODEL_ONLY: [u8; 4] = [70, 190, 90, 255];
const NEITHER: [u8; 4] = [28, 28, 34, 255];

/// Score `model` against `sheet`, both scaled to the same height and lined up
/// on their centers.
fn compare(model: &Mask, sheet: &Mask) -> (Score, Panel) {
    let (model, sheet) = (model.cropped(), sheet.cropped());
    let aspect = |m: &Mask| m.w as f32 / m.h as f32;
    let width = aspect(&model) / aspect(&sheet) - 1.0;
    let (model, sheet) = (model.scaled(HEIGHT), sheet.scaled(HEIGHT));
    let (cm, cs) = (model.center(), sheet.center());
    // A canvas wide enough for both, each centered on the middle.
    let reach = |m: &Mask, c: f32| c.max(m.w as f32 - c);
    let half = reach(&model, cm).max(reach(&sheet, cs)).ceil() as usize + 2;
    let w = half * 2;
    let offset = |c: f32| (half as f32 - c).round() as isize;
    let (om, os) = (offset(cm), offset(cs));
    let inside = |m: &Mask, o: isize, x: usize, y: usize| {
        let sx = x as isize - o;
        sx >= 0 && (sx as usize) < m.w && m.get(sx as usize, y)
    };
    let mut both = [0u32; 3];
    let mut either = [0u32; 3];
    let mut rgba = Vec::with_capacity(w * HEIGHT);
    for y in 0..HEIGHT {
        let band = (y * 3 / HEIGHT).min(2);
        for x in 0..w {
            let (a, b) = (inside(&model, om, x, y), inside(&sheet, os, x, y));
            both[band] += u32::from(a && b);
            either[band] += u32::from(a || b);
            rgba.push(match (a, b) {
                (true, true) => BOTH,
                (false, true) => SHEET_ONLY,
                (true, false) => MODEL_ONLY,
                (false, false) => NEITHER,
            });
        }
    }
    let ratio = |b: u32, e: u32| if e == 0 { 1.0 } else { b as f32 / e as f32 };
    let score = Score {
        overlap: ratio(both.iter().sum(), either.iter().sum()),
        bands: [0, 1, 2].map(|i| ratio(both[i], either[i])),
        width,
    };
    (score, Panel { w, h: HEIGHT, rgba })
}

/// Panels in a row, as a PNG.
fn side_by_side(panels: &[Panel]) -> Result<Vec<u8>, String> {
    const GAP: usize = 12;
    let h = panels.iter().map(|p| p.h).max().unwrap_or(1);
    let w = panels.iter().map(|p| p.w + GAP).sum::<usize>() + GAP;
    let mut img = image::RgbaImage::from_pixel(
        w as u32,
        (h + 2 * GAP) as u32,
        image::Rgba([12, 12, 16, 255]),
    );
    let mut left = GAP;
    for p in panels {
        for y in 0..p.h {
            for x in 0..p.w {
                img.put_pixel(
                    (left + x) as u32,
                    (GAP + y) as u32,
                    image::Rgba(p.rgba[y * p.w + x]),
                );
            }
        }
        left += p.w + GAP;
    }
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rectangle `w` by `h` as two flat triangles.
    fn rect(w: f32, h: f32) -> Vec<[Vec2; 3]> {
        let [a, b, c, d] = [
            Vec2::ZERO,
            Vec2::new(w, 0.0),
            Vec2::new(w, h),
            Vec2::new(0.0, h),
        ];
        vec![[a, b, c], [a, d, c]]
    }

    #[test]
    fn a_shape_fits_itself() {
        let m = Mask::of_triangles(&rect(1.0, 2.0), 100);
        assert_eq!((m.w, m.h), (50, 100));
        assert!(m.on.iter().all(|&on| on));
        let (score, _) = compare(&m, &m.clone());
        assert!((score.overlap - 1.0).abs() < 1e-6);
        assert!(score.width.abs() < 1e-6);
    }

    #[test]
    fn size_and_place_do_not_matter() {
        let small = Mask::of_triangles(&rect(1.0, 2.0), 60);
        let big = Mask::of_triangles(&rect(1.0, 2.0), 240);
        let (score, _) = compare(&small, &big);
        assert!(score.overlap > 0.97, "{score}");
    }

    #[test]
    fn a_wider_shape_scores_its_overlap() {
        // Twice as wide, same height, centered: half of the union is shared.
        let narrow = Mask::of_triangles(&rect(1.0, 2.0), 200);
        let wide = Mask::of_triangles(&rect(2.0, 2.0), 200);
        let (score, _) = compare(&wide, &narrow);
        assert!((score.overlap - 0.5).abs() < 0.02, "{score}");
        assert!((score.width - 1.0).abs() < 0.02, "{score}");
    }

    #[test]
    fn either_winding_fills() {
        let [a, b, c] = [Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)];
        let one = Mask::of_triangles(&[[a, b, c]], 50);
        let other = Mask::of_triangles(&[[a, c, b]], 50);
        assert_eq!(one, other);
        assert!(one.on.iter().filter(|&&on| on).count() > 1000);
    }
}

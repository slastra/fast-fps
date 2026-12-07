//! Bodies modeled in Blender (`art/blender/`), read from the `.glb` exported
//! with them (`assets/models/`), built into the game so a body is there the
//! moment it spawns, natively, in a browser and on a dedicated server alike.
//!
//! A model has one object per rig bone, named after it (`Torso`, `UpperArmL`
//! ...), each with its origin on that bone's joint at rest: its mesh is then
//! the bone's own piece. Transforms and hierarchy in the file are ignored. Its
//! flat-colored materials become the parts' colors, faceted and shaded like
//! the rest of the game (`kit.rs`); a material called `glow` lights up in the
//! kind's glow color, like the eyes.
//!
//! Blender's model faces -Y, its left at +X; glTF turns that Y-up, facing
//! +Z. The game faces -Z, so every point is turned half round about Y.

use std::sync::Arc;

use bevy::prelude::*;

use super::rig::{Bone, GLOWS, SKELETON};
use crate::kit::{self, Part};

/// A model's parts by bone, read from the bytes of a `.glb`. Panics on a file
/// that isn't one: models are built in, so a broken one fails every run.
pub fn read(glb: &[u8]) -> Vec<(Bone, Part)> {
    let gltf = gltf::Gltf::from_slice(glb).expect("a model is a valid .glb");
    let blob = gltf.blob.as_deref();
    let mut parts = Vec::new();
    for node in gltf.nodes() {
        let (Some(name), Some(mesh)) = (node.name(), node.mesh()) else {
            continue;
        };
        let Some(bone) = bone_named(name) else {
            continue;
        };
        for primitive in mesh.primitives() {
            let material = primitive.material();
            let glows = material.name() == Some("glow");
            let [r, g, b, _] = material.pbr_metallic_roughness().base_color_factor();
            let reader = primitive.reader(|_| blob);
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let points: Vec<Vec3> = positions.map(|[x, y, z]| Vec3::new(-x, y, -z)).collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..points.len() as u32).collect(),
            };
            let tris: Arc<[[Vec3; 3]]> = indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| points[i as usize]))
                .collect();
            // A glowing part takes its color from the glow material.
            let color = if glows {
                Color::WHITE
            } else {
                Color::linear_rgb(r, g, b)
            };
            let part = kit::tris(tris, color);
            parts.push((bone, if glows { part.tagged(GLOWS) } else { part }));
        }
    }
    parts
}

/// The rig bone a model's object is named after.
fn bone_named(name: &str) -> Option<Bone> {
    SKELETON
        .iter()
        .map(|def| def.bone)
        .find(|bone| format!("{bone:?}") == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_have_a_piece_on_every_bone_and_glowing_eyes() {
        let models: [&[u8]; 2] = [
            include_bytes!("../../assets/models/bloater.glb"),
            include_bytes!("../../assets/models/brute.glb"),
        ];
        for glb in models {
            let parts = read(glb);
            for def in &SKELETON {
                assert!(
                    parts.iter().any(|(b, _)| *b == def.bone),
                    "no piece on {:?}",
                    def.bone
                );
            }
            assert!(
                parts
                    .iter()
                    .any(|(b, p)| *b == Bone::Head && p.tag == GLOWS)
            );
        }
        // The bloater's boils glow too.
        let bloater = read(include_bytes!("../../assets/models/bloater.glb"));
        assert!(
            bloater
                .iter()
                .any(|(b, p)| *b == Bone::Torso && p.tag == GLOWS)
        );
    }

    #[test]
    fn a_model_faces_the_way_the_game_does() {
        // Blender's -Y front comes out at -Z: the belly sticks out forward,
        // and the left arm (Blender +X) is at -X, like the rig's.
        let parts = read(include_bytes!("../../assets/models/bloater.glb"));
        let mut rng = rand::SeedableRng::seed_from_u64(1);
        let bounds = |bone: Bone, rng: &mut rand::rngs::StdRng| {
            let meshes = parts
                .iter()
                .filter(|(b, _)| *b == bone)
                .map(|(_, p)| kit::merge(std::slice::from_ref(p), rng));
            meshes
                .flat_map(|m| crate::lowpoly::positions(&m))
                .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
        };
        let (lo, hi) = bounds(Bone::Torso, &mut rng);
        assert!(-lo.z > hi.z + 0.1, "belly forward: {lo} {hi}");
        let (lo, hi) = bounds(Bone::Head, &mut rng);
        assert!(
            lo.y > -0.05 && hi.y > 0.2,
            "head above its joint: {lo} {hi}"
        );
    }
}

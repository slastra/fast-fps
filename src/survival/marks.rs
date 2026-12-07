//! What a zombie's perks look like on its body, so a player can tell what
//! they're up against: glowing ears, red hands, a green chest, shoulder
//! plates, a sick mouth, yellow blisters, a plate on the head, purple eyes
//! (`survival/perks.rs` names each). Elites, with two perks or more, are a
//! tenth bigger with burning eyes.
//!
//! These are simple shapes stuck to the body's bones for now; Phase D
//! gives each perk a proper look.

use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    perks::{
        ARMORED, FRENZY, KEEN_EARS, REGROWTH, RISE_AGAIN, THICK_SKULL, VIRULENT, VOLATILE, elite,
        has,
    },
    protocol::Perks,
};
use crate::{
    avatar::rig::{AvatarRig, Bone},
    net::Mob,
};

/// How much bigger an elite is.
const ELITE_SCALE: f32 = 1.1;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, make_assets)
        .add_systems(Update, mark);
}

#[derive(Resource)]
struct MarkAssets {
    ball: Handle<Mesh>,
    cube: Handle<Mesh>,
    plate: Handle<StandardMaterial>,
    ears: Handle<StandardMaterial>,
    red: Handle<StandardMaterial>,
    green: Handle<StandardMaterial>,
    sick: Handle<StandardMaterial>,
    blister: Handle<StandardMaterial>,
    purple: Handle<StandardMaterial>,
    fierce: Handle<StandardMaterial>,
}

fn make_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |r: f32, g: f32, b: f32, k: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            emissive: LinearRgba::rgb(r, g, b) * k,
            ..default()
        })
    };
    let ears = glow(0.35, 0.85, 1.0, 6.0);
    let red = glow(1.0, 0.12, 0.08, 8.0);
    let green = glow(0.35, 1.0, 0.3, 5.0);
    let sick = glow(0.6, 0.9, 0.15, 6.0);
    let blister = glow(1.0, 0.85, 0.2, 5.0);
    let purple = glow(0.75, 0.25, 1.0, 12.0);
    let fierce = glow(1.0, 0.55, 0.2, 14.0);
    let plate = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.6, 0.55),
        metallic: 0.5,
        perceptual_roughness: 0.4,
        ..default()
    });
    commands.insert_resource(MarkAssets {
        ball: meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap()),
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        plate,
        ears,
        red,
        green,
        sick,
        blister,
        purple,
        fierce,
    });
}

/// The zombies already marked.
#[derive(Component)]
struct Marked;

/// One shape: on which bone, which mesh and material, where (in the bone's
/// space; -Z is the way it faces) and how big.
type Part<'a> = (
    Bone,
    &'a Handle<Mesh>,
    &'a Handle<StandardMaterial>,
    Vec3,
    Vec3,
);

/// The shapes for a set of perks.
fn parts(set: u8, a: &MarkAssets) -> Vec<Part<'_>> {
    let mut parts: Vec<Part> = Vec::new();
    let mut add = |bone, mesh, material, at: [f32; 3], size: [f32; 3]| {
        parts.push((bone, mesh, material, Vec3::from(at), Vec3::from(size)));
    };
    if has(set, KEEN_EARS) {
        for x in [-0.14, 0.14] {
            add(
                Bone::Head,
                &a.ball,
                &a.ears,
                [x, 0.13, 0.0],
                [0.05, 0.1, 0.08],
            );
        }
    }
    if has(set, FRENZY) {
        for bone in [Bone::ForearmL, Bone::ForearmR] {
            add(bone, &a.ball, &a.red, [0.0, -0.28, 0.0], [0.1, 0.1, 0.1]);
        }
    }
    if has(set, REGROWTH) {
        add(
            Bone::Torso,
            &a.ball,
            &a.green,
            [0.0, 0.2, -0.13],
            [0.17, 0.17, 0.05],
        );
    }
    if has(set, ARMORED) {
        for bone in [Bone::UpperArmL, Bone::UpperArmR] {
            add(bone, &a.cube, &a.plate, [0.0, 0.08, 0.0], [0.3, 0.1, 0.32]);
        }
    }
    if has(set, VIRULENT) {
        add(
            Bone::Head,
            &a.cube,
            &a.sick,
            [0.0, 0.08, -0.15],
            [0.11, 0.04, 0.04],
        );
    }
    if has(set, VOLATILE) {
        for at in [[0.1, 0.27, 0.12], [-0.09, 0.15, 0.13], [0.06, 0.06, -0.13]] {
            add(Bone::Torso, &a.ball, &a.blister, at, [0.08, 0.08, 0.08]);
        }
    }
    if has(set, THICK_SKULL) {
        add(
            Bone::Head,
            &a.cube,
            &a.plate,
            [0.0, 0.37, -0.02],
            [0.34, 0.08, 0.36],
        );
    }
    // Eyes: purple for Rise Again, burning for any other elite.
    let eyes = if has(set, RISE_AGAIN) {
        Some(&a.purple)
    } else if elite(set) {
        Some(&a.fierce)
    } else {
        None
    };
    if let Some(eyes) = eyes {
        for x in [-0.055, 0.055] {
            add(
                Bone::Head,
                &a.ball,
                eyes,
                [x, 0.19, -0.165],
                [0.06, 0.045, 0.03],
            );
        }
    }
    parts
}

/// Mark each zombie once its body is built.
fn mark(
    new: Query<(Entity, &Perks, &AvatarRig), (With<Mob>, Without<Marked>)>,
    mut roots: Query<&mut Transform>,
    assets: Res<MarkAssets>,
    mut commands: Commands,
) {
    for (entity, perks, rig) in &new {
        commands.entity(entity).insert(Marked);
        for (bone, mesh, material, at, size) in parts(perks.0, &assets) {
            commands.entity(rig.bones[bone.index()]).with_child((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(at).with_scale(size),
                NotShadowCaster,
            ));
        }
        // Bigger from the feet up, which are 0.9 m below its middle.
        if elite(perks.0)
            && let Ok(mut root) = roots.get_mut(rig.root)
        {
            root.scale = Vec3::splat(ELITE_SCALE);
            root.translation.y = 0.9 * (ELITE_SCALE - 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::perks::bit;

    #[test]
    fn each_perk_has_a_mark() {
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let a = MarkAssets {
            ball: meshes.add(Cuboid::default()),
            cube: meshes.add(Cuboid::default()),
            plate: materials.add(StandardMaterial::default()),
            ears: materials.add(StandardMaterial::default()),
            red: materials.add(StandardMaterial::default()),
            green: materials.add(StandardMaterial::default()),
            sick: materials.add(StandardMaterial::default()),
            blister: materials.add(StandardMaterial::default()),
            purple: materials.add(StandardMaterial::default()),
            fierce: materials.add(StandardMaterial::default()),
        };
        assert!(parts(0, &a).is_empty());
        for p in 0..8 {
            assert!(!parts(bit(p), &a).is_empty(), "perk {p}");
        }
        // An elite's eyes burn.
        let two = bit(FRENZY) | bit(ARMORED);
        assert_eq!(parts(two, &a).len(), 4 + 2);
    }
}

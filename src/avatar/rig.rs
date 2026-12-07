//! The skeleton other players are drawn with: eleven bones, each a joint
//! entity with one or more boxes hanging off it.
//!
//! Positions are relative to the player entity, which sits at the collider
//! center, 0.9 m above the feet, facing -Z. Limb bones point down their local
//! -Y so the IK solver and the ragdoll hinges agree on axes.

use bevy::prelude::*;
use rand::{SeedableRng, rngs::StdRng};

use super::physique::{self, Frame, Paints, Physique};
use crate::{
    kit::{self, Part},
    lowpoly, render, weapon,
};

/// Ground level relative to the player entity.
pub const FEET_Y: f32 = -0.9;
/// Upper and lower arm lengths.
pub const ARM: (f32, f32) = (0.29, 0.29);
/// Thigh and shin lengths.
pub const LEG: (f32, f32) = (0.37, 0.37);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bone {
    Hips,
    Torso,
    Head,
    UpperArmL,
    ForearmL,
    UpperArmR,
    ForearmR,
    ThighL,
    ShinL,
    ThighR,
    ShinR,
}

pub const BONE_COUNT: usize = 11;

impl Bone {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn offset(self) -> Vec3 {
        Vec3::from(SKELETON[self.index()].offset)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Paint {
    Team,
    TeamDark,
    Dark,
    Boot,
    /// The glowing visor.
    Glow,
}

pub struct BoxDef {
    pub size: [f32; 3],
    pub center: [f32; 3],
    pub paint: Paint,
}

/// How the ragdoll connects a bone to its parent. Angles in radians.
#[derive(Clone, Copy)]
pub enum JointKind {
    Root,
    Ball {
        swing: f32,
        twist: f32,
    },
    /// Rotation about local X between `min` and `max`.
    Hinge {
        min: f32,
        max: f32,
    },
}

pub struct BoneDef {
    pub bone: Bone,
    pub parent: Option<Bone>,
    /// Joint position in the parent's frame at rest.
    pub offset: [f32; 3],
    /// The first box is also the ragdoll collider.
    pub boxes: &'static [BoxDef],
    pub joint: JointKind,
}

const fn bx(size: [f32; 3], center: [f32; 3], paint: Paint) -> BoxDef {
    BoxDef {
        size,
        center,
        paint,
    }
}

const UPPER_ARM: &[BoxDef] = &[bx([0.12, 0.30, 0.13], [0.0, -0.14, 0.0], Paint::TeamDark)];
const FOREARM: &[BoxDef] = &[
    bx([0.10, 0.25, 0.11], [0.0, -0.115, 0.0], Paint::Team),
    bx([0.09, 0.08, 0.10], [0.0, -0.27, 0.0], Paint::Dark),
];
const THIGH: &[BoxDef] = &[bx([0.16, 0.38, 0.18], [0.0, -0.18, 0.0], Paint::Dark)];
const SHIN: &[BoxDef] = &[
    bx([0.14, 0.30, 0.16], [0.0, -0.14, 0.0], Paint::Dark),
    bx([0.15, 0.10, 0.27], [0.0, -0.32, -0.05], Paint::Boot),
];

/// Parents always come before their children.
pub const SKELETON: [BoneDef; BONE_COUNT] = [
    BoneDef {
        bone: Bone::Hips,
        parent: None,
        offset: [0.0, -0.14, 0.0],
        boxes: &[bx([0.38, 0.18, 0.24], [0.0, 0.02, 0.0], Paint::Dark)],
        joint: JointKind::Root,
    },
    BoneDef {
        bone: Bone::Torso,
        parent: Some(Bone::Hips),
        offset: [0.0, 0.10, 0.0],
        boxes: &[
            bx([0.50, 0.50, 0.28], [0.0, 0.27, 0.0], Paint::Team),
            bx([0.32, 0.30, 0.10], [0.0, 0.30, 0.18], Paint::Dark),
        ],
        joint: JointKind::Ball {
            swing: 0.5,
            twist: 0.4,
        },
    },
    BoneDef {
        bone: Bone::Head,
        parent: Some(Bone::Torso),
        offset: [0.0, 0.54, 0.0],
        boxes: &[
            bx([0.30, 0.30, 0.30], [0.0, 0.17, 0.0], Paint::TeamDark),
            bx([0.26, 0.07, 0.04], [0.0, 0.19, -0.15], Paint::Glow),
        ],
        joint: JointKind::Ball {
            swing: 0.7,
            twist: 0.8,
        },
    },
    BoneDef {
        bone: Bone::UpperArmL,
        parent: Some(Bone::Torso),
        offset: [-0.31, 0.46, 0.0],
        boxes: UPPER_ARM,
        joint: JointKind::Ball {
            swing: 1.9,
            twist: 1.4,
        },
    },
    BoneDef {
        bone: Bone::ForearmL,
        parent: Some(Bone::UpperArmL),
        offset: [0.0, -0.29, 0.0],
        boxes: FOREARM,
        joint: JointKind::Hinge { min: 0.0, max: 2.5 },
    },
    BoneDef {
        bone: Bone::UpperArmR,
        parent: Some(Bone::Torso),
        offset: [0.31, 0.46, 0.0],
        boxes: UPPER_ARM,
        joint: JointKind::Ball {
            swing: 1.9,
            twist: 1.4,
        },
    },
    BoneDef {
        bone: Bone::ForearmR,
        parent: Some(Bone::UpperArmR),
        offset: [0.0, -0.29, 0.0],
        boxes: FOREARM,
        joint: JointKind::Hinge { min: 0.0, max: 2.5 },
    },
    BoneDef {
        bone: Bone::ThighL,
        parent: Some(Bone::Hips),
        offset: [-0.10, -0.04, 0.0],
        boxes: THIGH,
        joint: JointKind::Ball {
            swing: 1.5,
            twist: 0.6,
        },
    },
    BoneDef {
        bone: Bone::ShinL,
        parent: Some(Bone::ThighL),
        offset: [0.0, -0.37, 0.0],
        boxes: SHIN,
        joint: JointKind::Hinge {
            min: -2.5,
            max: 0.0,
        },
    },
    BoneDef {
        bone: Bone::ThighR,
        parent: Some(Bone::Hips),
        offset: [0.10, -0.04, 0.0],
        boxes: THIGH,
        joint: JointKind::Ball {
            swing: 1.5,
            twist: 0.6,
        },
    },
    BoneDef {
        bone: Bone::ShinR,
        parent: Some(Bone::ThighR),
        offset: [0.0, -0.37, 0.0],
        boxes: SHIN,
        joint: JointKind::Hinge {
            min: -2.5,
            max: 0.0,
        },
    },
];

/// One drawn box, kept so a ragdoll can be built from the same meshes.
#[derive(Clone)]
pub struct RigPart {
    pub bone: Bone,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub center: Vec3,
    pub glow: bool,
}

#[derive(Component, Clone)]
pub struct AvatarRig {
    /// Parent of every bone; hide this to hide the body.
    pub root: Entity,
    pub bones: [Entity; BONE_COUNT],
    /// Holds the gun models. Positioned in `root` space by the animation.
    pub gun: Entity,
    pub parts: Vec<RigPart>,
    /// The vertex-colored material shared by body and gun.
    pub material: Handle<StandardMaterial>,
    /// The skeleton's sizes.
    pub frame: Frame,
    /// It carries guns (a player); a zombie's hands are empty, and it drops
    /// nothing when it dies.
    pub armed: bool,
}

pub fn player_color(owner: u64) -> Color {
    let hue = if owner == 0 {
        24.0
    } else {
        (owner.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 % 360.0
    };
    Color::hsl(hue, 0.65, 0.5)
}

/// How a body is painted and shaped: its main color, the darker trim, the
/// glow of the visor or eyes, and for a mob, parts it lacks or adds.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub body: Color,
    pub trim: Color,
    pub glow: Color,
    pub eyes: Eyes,
    /// Bones drawn without their boxes (a crawler's legs). The bones are
    /// still there, so the skeleton and ragdoll work the same.
    pub hide: &'static [Bone],
    /// Boxes added to bones (a bloater's belly).
    pub extras: &'static [Extra],
    /// Drawn from the shape kit (or a model, `model.rs`) instead of the
    /// player's boxes, on the physique's skeleton if it has one.
    pub form: Option<Form>,
    /// Drawn as a male or female body shaped by these numbers, on a
    /// skeleton sized by them (`physique.rs`), unless it has a `form`.
    pub physique: Option<Physique>,
}

/// A body modeled with the shape kit (`kit.rs`): each bone's parts, in that
/// bone's frame, merged into one mesh per bone (and one for whatever on it
/// glows, its parts tagged [`GLOWS`]). The bones are the players',
/// so it animates and falls as a ragdoll the same way.
/// The tag for a form's part that glows (a bloater's boils), in the eyes'
/// color.
pub const GLOWS: u8 = 1;

#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub parts: fn() -> Vec<(Bone, Part)>,
    /// Where the eyes sit, between them, in the head's frame (they face -z);
    /// none if `eye` is 0 (a model with its own).
    pub eyes: [f32; 3],
    /// How far apart the eyes are, and how big.
    pub spread: f32,
    pub eye: f32,
}

impl Look {
    /// Painted these colors, shaped like a player.
    pub const fn new(body: Color, trim: Color, glow: Color) -> Self {
        Self {
            body,
            trim,
            glow,
            eyes: Eyes::Visor,
            hide: &[],
            extras: &[],
            form: None,
            physique: None,
        }
    }

    /// The skeleton it's drawn on.
    pub fn frame(&self) -> Frame {
        self.physique.map_or(Frame::PLAYER, |p| p.frame())
    }

    /// Its kit parts by bone, and where its eyes go (between them, how far
    /// apart, how big), if it's built from the kit.
    fn kit(&self) -> Option<(Vec<(Bone, Part)>, ([f32; 3], f32, f32))> {
        if let Some(f) = self.form {
            return Some(((f.parts)(), (f.eyes, f.spread, f.eye)));
        }
        if let Some(p) = &self.physique {
            let paints = Paints {
                top: self.body,
                bottom: self.trim,
                ..Paints::ZOMBIE
            };
            let mut parts = physique::body(p, &paints);
            parts.retain(|(bone, _)| !self.hide.contains(bone));
            return Some((parts, physique::eyes(p)));
        }
        None
    }
}

/// What glows on the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eyes {
    /// A players' visor: one bar.
    Visor,
    /// Two close dots.
    Dots,
}

/// A box added to a bone, in the bone's frame.
#[derive(Clone, Copy, Debug)]
pub struct Extra {
    pub bone: Bone,
    pub size: [f32; 3],
    pub center: [f32; 3],
    pub paint: Paint,
}

/// Meshes and materials that bodies of one kind share (mobs of a kind all
/// look alike, so they're built once). Filled by the first body built.
#[derive(Default)]
pub struct Shared {
    meshes: Vec<Handle<Mesh>>,
    materials: Option<(Handle<StandardMaterial>, Handle<StandardMaterial>)>,
}

impl Shared {
    /// The glowing material (eyes, boils) bodies of this kind share.
    pub fn glow(&self) -> Option<&Handle<StandardMaterial>> {
        self.materials.as_ref().map(|m| &m.1)
    }
}

/// Build a player's joint hierarchy and boxes under `player`, in their
/// color, carrying every gun.
pub fn spawn(
    commands: &mut Commands,
    player: Entity,
    owner: u64,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> AvatarRig {
    let team = player_color(owner);
    let look = Look::new(team, team.darker(0.14), team);
    spawn_with(commands, player, owner, look, true, meshes, materials, None)
}

/// Build a body under `parent`: painted as `look`, its boxes shaped from
/// `seed`, with the guns or not, and sharing `shared` meshes when given.
#[allow(clippy::too_many_arguments)]
pub fn spawn_with(
    commands: &mut Commands,
    parent: Entity,
    seed: u64,
    look: Look,
    guns: bool,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    mut shared: Option<&mut Shared>,
) -> AvatarRig {
    let mut rng = StdRng::seed_from_u64(seed);
    let made = shared.as_ref().and_then(|s| s.materials.clone());
    let (material, glow) = made.unwrap_or_else(|| {
        let material = materials.add(StandardMaterial {
            perceptual_roughness: 0.85,
            ..default()
        });
        let glow = materials.add(StandardMaterial {
            base_color: look.glow,
            emissive: look.glow.to_linear() * 8.0,
            ..default()
        });
        (material, glow)
    });
    if let Some(shared) = shared.as_mut() {
        shared.materials = Some((material.clone(), glow.clone()));
    }
    let player = parent;
    let mut box_index = 0;

    let root = commands
        .spawn((
            Name::new("Avatar"),
            Transform::default(),
            Visibility::default(),
            ChildOf(player),
        ))
        .id();

    let plan = layout(&look);
    let frame = look.frame();
    // The form's parts, by bone, built only if a mesh has to be made.
    let mut forms: Option<Vec<(Bone, Part)>> = None;
    let mut bones = [Entity::PLACEHOLDER; BONE_COUNT];
    let mut parts = Vec::new();
    for def in &SKELETON {
        let parent = def.parent.map_or(root, |p| bones[p.index()]);
        let joint = commands
            .spawn((
                Transform::from_translation(frame.offset(def.bone)),
                Visibility::default(),
                ChildOf(parent),
            ))
            .id();
        bones[def.bone.index()] = joint;

        for (slot, center) in plan
            .iter()
            .filter(|p| p.0.bone() == def.bone)
            .map(|p| (&p.0, p.1))
        {
            let is_glow = matches!(slot, Slot::Glow(..) | Slot::Form(_, true));
            let reuse = shared
                .as_ref()
                .and_then(|s| s.meshes.get(box_index).cloned());
            let mesh = reuse.unwrap_or_else(|| meshes.add(slot.mesh(&look, &mut rng, &mut forms)));
            let mat = if is_glow {
                glow.clone()
            } else {
                material.clone()
            };
            if let Some(shared) = shared.as_mut()
                && shared.meshes.len() == box_index
            {
                shared.meshes.push(mesh.clone());
            }
            box_index += 1;
            let mut part = commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(center),
                ChildOf(joint),
            ));
            if is_glow {
                part.insert(render::no_shadow());
            }
            parts.push(RigPart {
                bone: def.bone,
                mesh,
                material: mat,
                center,
                glow: is_glow,
            });
        }
    }

    let gun = commands
        .spawn((
            Name::new("Gun mount"),
            Transform::default(),
            Visibility::default(),
            ChildOf(root),
        ))
        .id();
    if guns {
        let gun_material = MeshMaterial3d(material.clone());
        commands.entity(gun).with_children(|mount| {
            weapon::spawn_avatar_guns(mount, &gun_material);
        });
    }

    AvatarRig {
        root,
        bones,
        gun,
        parts,
        material,
        frame,
        armed: guns,
    }
}

/// One drawn piece of a body: a box, a bone's kit parts, or an eye.
enum Slot {
    Box(Bone, Vec3, Paint),
    /// A bone's kit parts: those that glow, or the rest.
    Form(Bone, bool),
    Glow(Bone, Vec3),
}

impl Slot {
    fn bone(&self) -> Bone {
        match self {
            Slot::Box(b, ..) | Slot::Form(b, _) | Slot::Glow(b, _) => *b,
        }
    }

    /// Its mesh, in the bone's frame around its center. `forms` caches the
    /// look's kit parts.
    fn mesh(&self, look: &Look, rng: &mut StdRng, forms: &mut Option<Vec<(Bone, Part)>>) -> Mesh {
        match self {
            Slot::Box(_, size, paint) => {
                let color = match paint {
                    Paint::Team => look.body,
                    Paint::TeamDark => look.trim,
                    Paint::Dark => Color::srgb(0.09, 0.09, 0.11),
                    Paint::Boot | Paint::Glow => Color::srgb(0.04, 0.04, 0.05),
                };
                lowpoly::block(*size, color, 0.08, rng)
            }
            Slot::Glow(_, size) => Cuboid::from_size(*size).into(),
            Slot::Form(bone, glows) => {
                let all = forms.get_or_insert_with(|| look.kit().map_or_else(Vec::new, |k| k.0));
                let mine: Vec<Part> = all
                    .iter()
                    .filter(|(b, p)| b == bone && (p.tag == GLOWS) == *glows)
                    .map(|(_, p)| p.clone())
                    .collect();
                kit::merge(&mine, rng)
            }
        }
    }
}

/// What a body of this look is drawn with, bone by bone, and where each
/// piece's center is in its bone's frame.
fn layout(look: &Look) -> Vec<(Slot, Vec3)> {
    let mut plan = Vec::new();
    let formed = look.kit();
    for def in &SKELETON {
        let bone = def.bone;
        if let Some((parts, (eyes, spread, eye))) = &formed {
            for glows in [false, true] {
                if parts
                    .iter()
                    .any(|(b, p)| *b == bone && (p.tag == GLOWS) == glows)
                {
                    plan.push((Slot::Form(bone, glows), Vec3::ZERO));
                }
            }
            if bone == Bone::Head && *eye > 0.0 {
                for side in [-1.0, 1.0] {
                    let at = Vec3::from(*eyes) + Vec3::X * spread / 2.0 * side;
                    plan.push((Slot::Glow(bone, Vec3::new(*eye, *eye, 0.04)), at));
                }
            }
        } else if !look.hide.contains(&bone) {
            for b in def.boxes {
                let (size, center) = (Vec3::from(b.size), Vec3::from(b.center));
                if matches!(b.paint, Paint::Glow) && look.eyes == Eyes::Dots {
                    for side in [-1.0, 1.0] {
                        let dot = Vec3::new(0.065 * side, 0.01, 0.0);
                        plan.push((Slot::Glow(bone, Vec3::new(0.06, 0.06, 0.04)), center + dot));
                    }
                } else if matches!(b.paint, Paint::Glow) {
                    plan.push((Slot::Glow(bone, size), center));
                } else {
                    plan.push((Slot::Box(bone, size, b.paint), center));
                }
            }
        }
        for e in look.extras.iter().filter(|e| e.bone == bone) {
            plan.push((
                Slot::Box(bone, Vec3::from(e.size), e.paint),
                Vec3::from(e.center),
            ));
        }
    }
    plan
}

/// A body of this look in a pose, as one mesh (its eyes in `look.glow`),
/// standing at the origin facing -z: for looking at it closely.
pub fn posed(look: &Look, seed: u64, pose: &super::anim::RigPose) -> Mesh {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut forms = None;
    let (frames, _) = pose.frames(Vec3::ZERO, 0.0);
    let meshes = layout(look).into_iter().map(|(slot, center)| {
        let mesh = match &slot {
            Slot::Glow(_, size) => lowpoly::block(*size, look.glow, 0.0, &mut rng),
            Slot::Form(_, true) => tint(slot.mesh(look, &mut rng, &mut forms), look.glow),
            _ => slot.mesh(look, &mut rng, &mut forms),
        };
        let (pos, rot) = frames[slot.bone().index()];
        mesh.transformed_by(Transform::from_translation(pos + rot * center).with_rotation(rot))
    });
    lowpoly::merge(meshes)
}

/// `mesh` all one color.
fn tint(mut mesh: Mesh, color: Color) -> Mesh {
    use bevy::mesh::VertexAttributeValues;
    let c = color.to_linear().to_f32_array();
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        colors.iter_mut().for_each(|v| *v = c);
    }
    mesh
}

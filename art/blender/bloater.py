"""The bloater, built in Blender from its concept sheet (art/concepts/people/bloater.jpg).

Run inside Blender (the Blender MCP, or Scripting > Run Script). It clears the scene,
builds one object per rig bone, named after it, and saves art/blender/bloater.blend.
`export.py` then writes assets/models/bloater.glb for the game.

Conventions, shared with `src/avatar/model.rs`:
- He faces -Y (Blender's front view), feet on z = 0. Blender +X is his left.
- Each object's origin sits on its bone's joint at rest, with no rotation or scale,
  so its mesh coordinates are the bone's own coordinates in the game.
- Materials are flat colors named skin, shirt, trousers, shoes; `glow` lights up in
  the game in the kind's glow color (the eyes and boils).
"""

import math
import os

import bmesh
import bpy
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__)) if "__file__" in dir() else None

# Joint positions at rest, feet at z = 0, from the bloater's physique
# (src/survival/looks.rs): 1.68 m, legs 0.82, arms 0.92, shoulders 1.1, weight 1.6.
S = 1.68 / 1.8
LEG = 0.37 * S * 0.82
ARM = 0.29 * S * 0.92
HIPS_Z = LEG * 2 + 0.02 * S
JOINTS = {
    "Hips": (0.0, 0.0, HIPS_Z),
    "Torso": (0.0, 0.0, HIPS_Z + 0.10 * S),
    "Head": (0.0, 0.0, HIPS_Z + 0.10 * S + 0.54 * S),
    "UpperArmL": (0.31 * 1.1 * 1.24 * S, 0.0, HIPS_Z + 0.10 * S + 0.46 * S),
    "UpperArmR": (-0.31 * 1.1 * 1.24 * S, 0.0, HIPS_Z + 0.10 * S + 0.46 * S),
    "ThighL": (0.10 * 1.56 * S, 0.0, HIPS_Z - 0.04 * S),
    "ThighR": (-0.10 * 1.56 * S, 0.0, HIPS_Z - 0.04 * S),
}
for side in "LR":
    ua = JOINTS["UpperArm" + side]
    JOINTS["Forearm" + side] = (ua[0], 0.0, ua[2] - ARM)
    th = JOINTS["Thigh" + side]
    JOINTS["Shin" + side] = (th[0], 0.0, th[2] - LEG)
PARENT = {
    "Torso": "Hips", "Head": "Torso",
    "UpperArmL": "Torso", "ForearmL": "UpperArmL",
    "UpperArmR": "Torso", "ForearmR": "UpperArmR",
    "ThighL": "Hips", "ShinL": "ThighL", "ThighR": "Hips", "ShinR": "ThighR",
}

COLORS = {
    "skin": (0.43, 0.49, 0.38),
    "shirt": (0.30, 0.32, 0.55),
    "trousers": (0.20, 0.21, 0.24),
    "shoes": (0.10, 0.10, 0.11),
    "glow": (0.75, 1.0, 0.3),
}


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def material(name):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    rgb = tuple(srgb_to_linear(c) for c in COLORS[name]) + (1.0,)
    mat.diffuse_color = rgb
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = rgb
    bsdf.inputs["Roughness"].default_value = 0.85
    if name == "glow":
        bsdf.inputs["Emission Color"].default_value = rgb
        bsdf.inputs["Emission Strength"].default_value = 6.0
    return mat


class Piece:
    """One bone's mesh, built in world coordinates, then moved onto its joint."""

    def __init__(self, bone):
        self.bone = bone
        self.bm = bmesh.new()
        self.mats = []

    def mat(self, name):
        if name not in self.mats:
            self.mats.append(name)
        return self.mats.index(name)

    def loft(self, rings, sides, color, cap_top=True, cap_bottom=True, skip=None, twist=0.0):
        """Rings of (z, rx, front, back, cx, cy): an outline `sides` around at height z,
        rx to each side, `front` toward -Y and `back` toward +Y, centered on (cx, cy).
        `skip(ring, seg)` leaves a face out (a torn opening)."""
        m = self.mat(color)
        loops = []
        for r, (z, rx, front, back, cx, cy) in enumerate(rings):
            loop = []
            for i in range(sides):
                a = 2 * math.pi * i / sides + twist
                s, c = math.sin(a), math.cos(a)
                ry = front if c < 0 else back
                # a = 0 points at +Y (the back); a = pi at the front.
                loop.append(self.bm.verts.new((cx + rx * s, cy + ry * c, z)))
            loops.append(loop)
        for r in range(len(loops) - 1):
            for i in range(sides):
                if skip and skip(r, i):
                    continue
                a, b = loops[r], loops[r + 1]
                j = (i + 1) % sides
                f = self.bm.faces.new((a[i], a[j], b[j], b[i]))
                f.material_index = m
        if cap_bottom:
            self.bm.faces.new(list(reversed(loops[0]))).material_index = m
        if cap_top:
            self.bm.faces.new(loops[-1]).material_index = m
        return loops

    def box(self, center, size, color, taper=1.0):
        """A box, its top `taper` times as wide as its bottom."""
        m = self.mat(color)
        cx, cy, cz = center
        hx, hy, hz = (s / 2 for s in size)
        vs = []
        for z in (-hz, hz):
            k = taper if z > 0 else 1.0
            for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                vs.append(self.bm.verts.new((cx + x * hx * k, cy + y * hy * k, cz + z)))
        for f in ((0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)):
            self.bm.faces.new([vs[i] for i in f]).material_index = m

    def ball(self, center, radius, color, scale=(1, 1, 1), subdiv=1):
        m = self.mat(color)
        made = bmesh.ops.create_icosphere(self.bm, subdivisions=subdiv, radius=radius)
        for v in made["verts"]:
            v.co = Vector((v.co.x * scale[0], v.co.y * scale[1], v.co.z * scale[2])) + Vector(center)
        for f in {f for v in made["verts"] for f in v.link_faces}:
            f.material_index = m

    def finish(self, collection):
        ox, oy, oz = JOINTS[self.bone]
        for v in self.bm.verts:
            v.co -= Vector((ox, oy, oz))
        bmesh.ops.recalc_face_normals(self.bm, faces=self.bm.faces)
        mesh = bpy.data.meshes.new(self.bone)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for name in self.mats:
            mesh.materials.append(material(name))
        for poly in mesh.polygons:
            poly.use_smooth = False
        obj = bpy.data.objects.new(self.bone, mesh)
        obj.location = (ox, oy, oz)
        collection.objects.link(obj)
        return obj


def jag(n, deep, shallow):
    """A torn hem: alternating depths around a loop of n."""
    return [deep if i % 2 else shallow for i in range(n)]


def belly_point(theta, phi, c, r):
    """A point on the belly's surface: theta around (0 = front), phi up from the middle."""
    x = r[0] * math.sin(theta) * math.cos(phi)
    y = -(r[1] if math.cos(theta) > 0 else r[2]) * math.cos(theta) * math.cos(phi)
    z = r[3] * math.sin(phi)
    return (c[0] + x, c[1] + y, c[2] + z)


def build():
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    for mesh in list(bpy.data.meshes):
        bpy.data.meshes.remove(mesh)
    col = bpy.context.scene.collection
    J = JOINTS
    objs = {}

    # Torso: a huge round belly pushed forward, the chest and shoulders over it, a
    # thick neck; an open, torn short-sleeved shirt over the top; glowing boils.
    t = Piece("Torso")
    tz = J["Torso"][2]
    belly_c = (0.0, -0.07, tz + 0.07)
    belly_r = (0.35, 0.42, 0.27, 0.36)  # side, front, back, up/down
    rings = []
    for k in range(9):
        phi = -math.pi / 2 + math.pi * k / 8
        z = belly_c[2] + belly_r[3] * math.sin(phi)
        w = math.cos(phi)
        rings.append((z, max(belly_r[0] * w, 0.02), max(belly_r[1] * w, 0.02),
                      max(belly_r[2] * w, 0.02), 0.0, belly_c[1]))
    t.loft(rings, 12, "skin")
    # Chest and shoulders: from the top of the belly to the neck.
    sz = J["UpperArmL"][2]
    chest = [
        (tz + 0.12, 0.35, 0.36, 0.28, -0.05),
        (tz + 0.28, 0.35, 0.30, 0.27, -0.03),
        (sz - 0.08, 0.37, 0.22, 0.22, 0.0),
        (sz + 0.03, 0.34, 0.15, 0.17, 0.01),
        (sz + 0.09, 0.14, 0.10, 0.10, 0.02),
    ]
    t.loft([(z, rx, f, b, 0.0, cy) for z, rx, f, b, cy in chest[1:]], 10, "skin", cap_bottom=False)
    t.loft([(sz + 0.06, 0.10, 0.09, 0.09, 0.0, 0.02), (J["Head"][2] + 0.03, 0.09, 0.08, 0.08, 0.0, 0.02)],
           8, "skin", cap_bottom=False)

    def body_at(z):
        """The body's outline at height z: the belly's and the chest's, whichever is
        bigger, as (rx, front, back, cy)."""
        best = (0.0, 0.0, 0.0, belly_c[1])
        dz = (z - belly_c[2]) / belly_r[3]
        if abs(dz) < 1:
            w = math.cos(math.asin(dz))
            best = (belly_r[0] * w, belly_r[1] * w - belly_c[1], belly_r[2] * w + belly_c[1], 0.0)
        for (z0, *a), (z1, *b) in zip(chest, chest[1:]):
            if z0 <= z <= z1:
                k = (z - z0) / (z1 - z0)
                rx, f, bk, cy = (a[i] + (b[i] - a[i]) * k for i in range(4))
                c = (rx, f - cy, bk + cy, 0.0)
                best = tuple(max(p, q) for p, q in zip(best[:3], c[:3])) + (0.0,)
        return best

    # The shirt: a shell just outside the body from the waist to the collar, the
    # belly bursting out of its open front, the hem torn.
    n = 14
    levels = [tz - 0.04, tz + 0.06, tz + 0.16, tz + 0.26, sz - 0.08, sz + 0.03, sz + 0.09]
    rings = []
    for z in levels:
        rx, f, b, _ = body_at(z)
        if z > sz + 0.05:
            rx, f, b = 0.17, 0.12, 0.13
        pad = 0.025
        rings.append((z, rx + pad, f + pad, b + pad, 0.0, 0.0))

    def opening(r, i):
        # Open down the front (the segments either side of a = pi): wide over the
        # belly, closing toward the collar.
        front = {0: (4, 5, 6, 7, 8, 9), 1: (4, 5, 6, 7, 8, 9), 2: (5, 6, 7, 8), 3: (6, 7), 4: (6, 7)}
        return i in front.get(r, ())

    shirt_loops = t.loft(rings, n, "shirt", cap_top=False, cap_bottom=False, skip=opening)
    for i, v in enumerate(shirt_loops[0]):
        v.co.z += 0.06 if i % 2 else 0.0
    # Torn edges down the opening: pull the edge verts in a jagged line.
    for r in (1, 2, 3):
        loop = shirt_loops[r]
        for i in (4, 10) if r < 2 else ((5, 9) if r == 2 else (6, 8)):
            loop[i].co.z += 0.03 if (i + r) % 2 else -0.02
    # Boils on the belly, back and shoulders.
    import random
    rng = random.Random(7)
    spots = [(0.3, -0.35), (-0.5, -0.1), (0.75, 0.2), (-0.2, 0.25), (0.1, -0.55), (-0.9, -0.3),
             (1.1, -0.2)]
    for theta, phi in spots:
        p = belly_point(theta, phi, belly_c, belly_r)
        t.ball(p, rng.uniform(0.028, 0.045), "glow")
    # On the back, through the shirt.
    for x, z in [(0.12, tz + 0.2), (-0.08, tz + 0.12), (0.2, tz + 0.02), (-0.18, tz + 0.27), (0.02, tz + 0.33)]:
        rx, f, b, _ = body_at(z)
        y = b * math.sqrt(max(0.0, 1 - (x / (rx + 0.03)) ** 2)) + 0.02
        t.ball((x, y, z), rng.uniform(0.03, 0.045), "glow")
    for x, y, z in [(0.27, -0.02, sz + 0.06), (-0.29, 0.03, sz + 0.05), (0.1, 0.17, sz - 0.05),
                    (-0.14, 0.2, sz - 0.12)]:
        t.ball((x, y, z), rng.uniform(0.025, 0.035), "glow")
    objs["Torso"] = t.finish(col)

    # Hips: the seat of his trousers and a belt line under the belly.
    h = Piece("Hips")
    hz = J["Hips"][2]
    h.loft([
        (hz - 0.10, 0.27, 0.17, 0.20, 0.0, 0.0),
        (hz + 0.02, 0.30, 0.22, 0.22, 0.0, -0.01),
        (hz + 0.12, 0.30, 0.25, 0.23, 0.0, -0.02),
    ], 10, "trousers")
    objs["Hips"] = h.finish(col)

    # Head: the zombies' block of a head, bald, with a heavy jaw, glowing dot eyes.
    hd = Piece("Head")
    z0 = J["Head"][2]
    size = 0.26 * S
    hd.box((0.0, 0.0, z0 + size * 0.5), (size * 1.14, size * 1.04, size * 0.98), "skin", taper=0.94)
    hd.box((0.0, -0.01, z0 + 0.02), (size * 1.05, size * 0.95, 0.07), "skin")
    for x in (-0.048, 0.048):
        hd.box((x, -size * 0.52 - 0.004, z0 + size * 0.6), (0.034, 0.012, 0.028), "glow")
    objs["Head"] = hd.finish(col)

    # Arms: thick and short, a torn sleeve over the top, a heavy hand.
    for side, sgn in (("L", 1), ("R", -1)):
        ua = Piece("UpperArm" + side)
        x, _, z = J["UpperArm" + side]
        ua.loft([(z - ARM - 0.02, 0.072, 0.075, 0.075, x, 0.0), (z - 0.12, 0.088, 0.09, 0.09, x, 0.0),
                 (z + 0.03, 0.085, 0.085, 0.085, x, 0.0)], 8, "skin")
        sleeve = ua.loft([(z - 0.15, 0.105, 0.105, 0.105, x, 0.0), (z - 0.02, 0.11, 0.11, 0.11, x, 0.0),
                          (z + 0.065, 0.09, 0.09, 0.09, x, 0.0)], 8, "shirt", cap_bottom=False)
        for i, v in enumerate(sleeve[0]):
            v.co.z += (0.04 if i % 2 else 0.0)
        objs["UpperArm" + side] = ua.finish(col)
        fa = Piece("Forearm" + side)
        x, _, z = J["Forearm" + side]
        fa.loft([(z - ARM + 0.04, 0.06, 0.06, 0.06, x, 0.0), (z - 0.04, 0.075, 0.075, 0.075, x, 0.0),
                 (z + 0.03, 0.074, 0.074, 0.074, x, 0.0)], 8, "skin")
        fa.box((x + 0.006 * sgn, -0.005, z - ARM - 0.02), (0.1, 0.11, 0.13), "skin", taper=1.1)
        objs["Forearm" + side] = fa.finish(col)

    # Legs: short and thick in dark trousers, wide shoes.
    for side in "LR":
        th = Piece("Thigh" + side)
        x, _, z = J["Thigh" + side]
        th.loft([(z - LEG - 0.02, 0.105, 0.105, 0.105, x, 0.0), (z - 0.08, 0.125, 0.125, 0.125, x, 0.0),
                 (z + 0.06, 0.13, 0.13, 0.13, x, 0.0)], 8, "trousers")
        objs["Thigh" + side] = th.finish(col)
        sh = Piece("Shin" + side)
        x, _, z = J["Shin" + side]
        sh.loft([(0.06, 0.09, 0.09, 0.09, x, 0.0), (z - 0.06, 0.1, 0.1, 0.1, x, 0.0),
                 (z + 0.03, 0.105, 0.105, 0.105, x, 0.0)], 8, "trousers")
        sh.box((x, -0.035, 0.045), (0.15, 0.27, 0.09), "shoes", taper=0.85)
        objs["Shin" + side] = sh.finish(col)

    # The rig's hierarchy, so a piece can be posed to look at; nothing is rotated
    # at rest, so a child sits at its joint less its parent's.
    for child, parent in PARENT.items():
        c = objs[child]
        c.parent = objs[parent]
        c.location = Vector(JOINTS[child]) - Vector(JOINTS[parent])
    return objs


if __name__ == "__main__" or True:
    build()

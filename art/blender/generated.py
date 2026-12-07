"""Make a game model from a generated shape (`sheet_to_mesh.py`): stood up at its
height, cut down to the game's faceted look, colored from its concept sheet in a few
flat colors, and split into one piece per rig bone on that kind's skeleton, as
`bloater.py` builds them by hand. A kind's own script (`brute.py`) says how.

Run inside Blender, from a kind's script. Conventions are `bloater.py`'s: it faces
-Y with its feet on z = 0, its left at +X; each piece's origin is its bone's joint.
"""

import colorsys
import math

import bmesh
import bpy
import numpy as np
from mathutils import Vector

PARENT = {
    "Torso": "Hips", "Head": "Torso",
    "UpperArmL": "Torso", "ForearmL": "UpperArmL",
    "UpperArmR": "Torso", "ForearmR": "UpperArmR",
    "ThighL": "Hips", "ShinL": "ThighL", "ThighR": "Hips", "ShinR": "ThighR",
}


def joints(height, legs=1.0, arms=1.0, shoulders=1.0, hips=1.0, weight=0.0):
    """Where `Physique::frame` (src/avatar/physique.rs) puts each joint at rest,
    feet at z = 0, for a physique of these numbers (the rest at their defaults)."""
    s = height / 1.8
    leg = 0.37 * s * legs
    arm = 0.29 * s * arms
    wide = 1 + 0.35 * weight
    hz = leg * 2 + 0.02 * s
    tz = hz + 0.10 * s
    j = {
        "Hips": (0.0, 0.0, hz),
        "Torso": (0.0, 0.0, tz),
        "Head": (0.0, 0.0, tz + 0.54 * s),
    }
    for side, sx in (("L", 1), ("R", -1)):
        ua = (sx * 0.31 * shoulders * (1 + 0.15 * weight) * s, 0.0, tz + 0.46 * s)
        th = (sx * 0.10 * hips * wide * s, 0.0, hz - 0.04 * s)
        j["UpperArm" + side] = ua
        j["Forearm" + side] = (ua[0], 0.0, ua[2] - arm)
        j["Thigh" + side] = th
        j["Shin" + side] = (th[0], 0.0, th[2] - leg)
    return j


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def material(name, srgb, glow=False):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    rgb = tuple(srgb_to_linear(c) for c in srgb) + (1.0,)
    mat.diffuse_color = rgb
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = rgb
    bsdf.inputs["Roughness"].default_value = 0.85
    if glow:
        bsdf.inputs["Emission Color"].default_value = rgb
        bsdf.inputs["Emission Strength"].default_value = 6.0
    return mat


def clear_scene():
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    for mesh in list(bpy.data.meshes):
        if mesh.users == 0:
            bpy.data.meshes.remove(mesh)


def load(path, height, faces):
    """The generated shape, `height` tall with its feet on z = 0, centered between
    its legs, cut down to about `faces` triangles: a bmesh."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    objs = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    bm = bmesh.new()
    for o in objs:
        mesh = o.data.copy()
        mesh.transform(o.matrix_world)
        bm.from_mesh(mesh)
        bpy.data.meshes.remove(mesh)
    for o in [o for o in bpy.data.objects if o not in before]:
        bpy.data.objects.remove(o, do_unlink=True)
    co = np.array([v.co[:] for v in bm.verts])
    k = height / (co[:, 2].max() - co[:, 2].min())
    co = (co - [0, 0, co[:, 2].min()]) * k
    # Its middle: between its legs, low down, where nothing else reaches.
    low = co[co[:, 2] < height * 0.15]
    middle = np.array([(low[:, 0].min() + low[:, 0].max()) / 2, (low[:, 1].min() + low[:, 1].max()) / 2, 0.0])
    for v, p in zip(bm.verts, co - middle):
        v.co = Vector(p)
    # Down to the game's faceted look.
    mesh = bpy.data.meshes.new("tmp")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("tmp", mesh)
    bpy.context.scene.collection.objects.link(obj)
    mod = obj.modifiers.new("cut", "DECIMATE")
    mod.ratio = min(1.0, faces / max(1, len(mesh.polygons)))
    with bpy.context.temp_override(object=obj, active_object=obj):
        bpy.ops.object.modifier_apply(modifier="cut")
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.meshes.remove(mesh)
    bmesh.ops.triangulate(bm, faces=bm.faces)
    # Every face wound outward: the game draws only the side a face's winding
    # turns out, so one wound inward would leave a hole.
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.faces.ensure_lookup_table()
    return bm


class Views:
    """The cut-out front, left and back views the shape was made from
    (`*_views_rgba.png`), to read colors off."""

    def __init__(self, path):
        img = bpy.data.images.load(path, check_existing=False)
        w, h = img.size
        px = np.array(img.pixels[:], dtype=np.float32).reshape(h, w, 4)[::-1]
        bpy.data.images.remove(img)
        n = w // h
        self.views = []
        for i in range(n):
            v = px[:, i * h:(i + 1) * h]
            solid = v[:, :, 3] > 0.99
            # Away from the outline, where the edge blends into nothing.
            inner = solid.copy()
            for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)):
                inner &= np.roll(np.roll(solid, dy, 0), dx, 1)
            ys, xs = np.nonzero(solid)
            self.views.append((v[:, :, :3], inner, (xs.min(), xs.max(), ys.min(), ys.max())))

    def color(self, view, u, w):
        """The color at `u` across (0 left, 1 right) and `w` down (0 top) of the
        figure in `view`, from the nearest pixel well inside it."""
        rgb, inner, (x0, x1, y0, y1) = self.views[view]
        x = int(round(x0 + u * (x1 - x0)))
        y = int(round(y0 + w * (y1 - y0)))
        h, wd = inner.shape
        for r in range(0, 12):
            for dy in range(-r, r + 1):
                for dx in (-r, r) if abs(dy) != r else range(-r, r + 1):
                    yy, xx = y + dy, x + dx
                    if 0 <= yy < h and 0 <= xx < wd and inner[yy, xx]:
                        return rgb[yy, xx]
        return None


def sample(bm, views):
    """Each face's color, read off the view that sees it most squarely: front or
    back by the faces turned that way, the side view for its left side (faces
    on its left half, turned out). The sheet has no view of its right side, and
    the side view hides the inside of a limb behind it, so the rest take the
    front's or the back's color."""
    co = np.array([v.co[:] for v in bm.verts])
    lo, hi = co.min(0), co.max(0)
    span = hi - lo
    out = []
    for f in bm.faces:
        c, n = f.calc_center_median(), f.normal
        w = (hi[2] - c.z) / span[2]
        if abs(n.y) >= abs(n.x) * 0.8 or n.x < 0 or c.x < 0:
            got = views.color(0, (c.x - lo[0]) / span[0], w) if n.y < 0 else views.color(2, (hi[0] - c.x) / span[0], w)
        else:
            got = views.color(1, (c.y - lo[1]) / span[1], w)
        if got is None:
            got = views.color(0, (c.x - lo[0]) / span[0], w)
        out.append(got if got is not None else np.array([0.5, 0.5, 0.5]))
    return np.array(out)


def classify(bm, colors, rule, smooth=3):
    """Name each face's color with `rule(r, g, b, h, s, v)`, then let each face
    take the name most of its neighbors have, `smooth` times over, so the
    sheet's highlights and shadows don't speckle the model."""
    names = [rule(*c, *colorsys.rgb_to_hsv(*c)) for c in colors]
    for _ in range(smooth):
        new = []
        for f, own in zip(bm.faces, names):
            votes = {own: 1.5}
            for e in f.edges:
                for g in e.link_faces:
                    if g is not f:
                        votes[names[g.index]] = votes.get(names[g.index], 0) + 1
            new.append(max(votes, key=votes.get))
        names = new
    return names


def build(bm, names, bone_of, palette, joints_at, eyes=None, glow=(0.9, 0.2, 1.0)):
    """One object per bone from the faces `bone_of(center)` gives it, each on its
    joint, colored from `palette` (name -> sRGB); `eyes` is a list of (center,
    size) boxes in the glow material, on the head."""
    col = bpy.context.scene.collection
    pieces = {}
    for f, name in zip(bm.faces, names):
        bone = bone_of(f.calc_center_median())
        pieces.setdefault(bone, []).append((f, name))
    mats = {name: material(name, rgb) for name, rgb in palette.items()}
    mats["glow"] = material("glow", glow, glow=True)
    objs = {}
    for bone in joints_at:
        out = bmesh.new()
        order = []
        joint = Vector(joints_at[bone])
        for f, name in pieces.get(bone, []):
            vs = [out.verts.new(v.co - joint) for v in f.verts]
            nf = out.faces.new(vs)
            if name not in order:
                order.append(name)
            nf.material_index = order.index(name)
        if bone == "Head" and eyes:
            if "glow" not in order:
                order.append("glow")
            for center, size in eyes:
                made = bmesh.ops.create_cube(out, size=1.0)
                for v in made["verts"]:
                    v.co = Vector((v.co.x * size[0], v.co.y * size[1], v.co.z * size[2])) + Vector(center) - joint
                for f in {f for v in made["verts"] for f in v.link_faces}:
                    f.material_index = order.index("glow")
        mesh = bpy.data.meshes.new(bone)
        out.to_mesh(mesh)
        out.free()
        for name in order:
            mesh.materials.append(mats[name])
        for p in mesh.polygons:
            p.use_smooth = False
        obj = bpy.data.objects.new(bone, mesh)
        obj.location = joint
        col.objects.link(obj)
        objs[bone] = obj
    for child, parent in PARENT.items():
        objs[child].parent = objs[parent]
        objs[child].location = Vector(joints_at[child]) - Vector(joints_at[parent])
    return objs


def face_front(bm, test):
    """The most forward (-Y) point of the faces whose centers pass `test`."""
    ys = [v.co.y for f in bm.faces if test(f.calc_center_median()) for v in f.verts]
    return min(ys)


def lerp_gap(table, z):
    """A side's split between body and arm at height z, from (z, x) rows."""
    table = sorted(table)
    if z <= table[0][0]:
        return table[0][1]
    for (z0, x0), (z1, x1) in zip(table, table[1:]):
        if z0 <= z <= z1:
            return x0 + (x1 - x0) * (z - z0) / (z1 - z0)
    return table[-1][1]


def mean(*xs):
    return sum(xs) / len(xs)


__all__ = ["joints", "clear_scene", "load", "Views", "sample", "classify", "build",
           "face_front", "lerp_gap", "mean", "math"]

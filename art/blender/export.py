"""Save the open model as art/blender/<name>.blend and export it for the game as
assets/models/<name>.glb. Run inside Blender with NAME set (the Blender MCP passes it),
after building the model with its own script (`bloater.py`).

The game reads each object's mesh by its name (a rig bone), in the object's own
coordinates; transforms and hierarchy are ignored (`src/avatar/model.rs`).
"""

import os

import bpy

NAME = globals().get("NAME", "bloater")
ROOT = os.path.abspath(os.path.join(os.path.dirname(globals().get("__file__", ".")), "..", ".."))


def export(name=NAME):
    blend = os.path.join(ROOT, "art", "blender", name + ".blend")
    glb = os.path.join(ROOT, "assets", "models", name + ".glb")
    os.makedirs(os.path.dirname(glb), exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=blend)
    bpy.ops.export_scene.gltf(
        filepath=glb,
        export_format="GLB",
        use_selection=False,
        export_yup=True,
        export_apply=False,
        export_normals=True,
        export_texcoords=False,
        export_materials="EXPORT",
        export_animations=False,
        export_extras=False,
        export_cameras=False,
        export_lights=False,
    )
    return blend, glb


print(export())

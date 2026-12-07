"""Turn a four-view concept sheet (front, left, back, three-quarter, as the sheets in
art/concepts/ are drawn) into a 3D shape with Tencent's Hunyuan3D-2mv, shape only.
`generated.py` then makes a game model of it.

Hunyuan3D-2 isn't part of this project. Set it up once, anywhere (about 8 GB, and
6 GB of GPU memory to run):

    git clone https://github.com/Tencent-Hunyuan/Hunyuan3D-2 && cd Hunyuan3D-2
    uv venv --python 3.11 && uv pip install torch torchvision \
        --index-url https://download.pytorch.org/whl/cu128
    uv pip install "diffusers==0.32.2" "transformers==4.49.0" einops opencv-python-headless \
        numpy omegaconf tqdm trimesh pymeshlab pygltflib xatlas accelerate
    uv pip install --no-deps -e .

(Newer diffusers and transformers can't read its weights.) Then, from that folder:

    .venv/bin/python ~/Projects/Rust/fast-fps/art/blender/sheet_to_mesh.py \
        art/concepts/people/brute_b.jpg art/blender/generated/brute.glb

Writes OUT.glb, OUT_views.png (the three cut-out views it was given, to look at)
and OUT_views_rgba.png (the same on transparency, to color the model from). Its
model license is Tencent's Hunyuan 3D 2.0 Community License (not for the EU, UK or
South Korea).
"""

import argparse
import importlib.util
import time
from pathlib import Path

import numpy as np
import torch
from PIL import Image

from hy3dgen.shapegen import Hunyuan3DDiTFlowMatchingPipeline

# The figures are cut from their plain backdrops the way fast-fps cuts its fit
# outlines (scripts/ref-masks.py), with no background-removal model.
_spec = importlib.util.spec_from_file_location(
    "ref_masks", Path(__file__).resolve().parents[2] / "scripts" / "ref-masks.py")
ref_masks = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ref_masks)


def panels(sheet: Image.Image, dark=90.0):
    """The sheet's four figures, cut out onto transparency."""
    pixels = np.asarray(sheet.convert("RGB")).astype(float)
    h, _, _ = pixels.shape
    rows = pixels[4 : h - 4]
    back = ref_masks.backdrop(rows.mean(-1), rows.max(-1) - rows.min(-1))
    cuts = ref_masks.splits(ref_masks.raw(rows, back, dark), 4)
    out = []
    for i in range(4):
        panel = rows[:, cuts[i] : cuts[i + 1]]
        fig = ref_masks.figure(panel, back, dark)
        rgba = np.dstack([panel, fig * 255.0]).astype(np.uint8)
        out.append(Image.fromarray(rgba, "RGBA"))
    return out


def square(image: Image.Image, margin=0.1):
    """Crop to the figure and center it on a white square, as the examples are."""
    box = image.getchannel("A").point(lambda a: 255 if a > 16 else 0).getbbox()
    image = image.crop(box)
    side = int(max(image.size) * (1 + 2 * margin))
    out = Image.new("RGBA", (side, side), (255, 255, 255, 0))
    out.alpha_composite(image, ((side - image.width) // 2, (side - image.height) // 2))
    return out.resize((512, 512), Image.LANCZOS)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("sheet")
    ap.add_argument("out")
    ap.add_argument("--steps", type=int, default=30)
    ap.add_argument("--octree", type=int, default=256)
    ap.add_argument("--seed", type=int, default=1234)
    args = ap.parse_args()

    front, left, back, _three = panels(Image.open(args.sheet))
    views = {"front": square(front), "left": square(left), "back": square(back)}
    strip = Image.new("RGBA", (512 * 3, 512), (255, 255, 255, 255))
    for i, v in enumerate(views.values()):
        strip.alpha_composite(v, (512 * i, 0))
    out = Path(args.out)
    strip.convert("RGB").save(out.with_name(out.stem + "_views.png"))
    clear = Image.new("RGBA", (512 * 3, 512), (0, 0, 0, 0))
    for i, v in enumerate(views.values()):
        clear.alpha_composite(v, (512 * i, 0))
    clear.save(out.with_name(out.stem + "_views_rgba.png"))

    pipeline = Hunyuan3DDiTFlowMatchingPipeline.from_pretrained(
        "tencent/Hunyuan3D-2mv", subfolder="hunyuan3d-dit-v2-mv", variant="fp16"
    )
    start = time.time()
    mesh = pipeline(
        image=views,
        num_inference_steps=args.steps,
        octree_resolution=args.octree,
        num_chunks=20000,
        generator=torch.manual_seed(args.seed),
        output_type="trimesh",
    )[0]
    print(f"generated in {time.time() - start:.1f} s: {len(mesh.vertices)} vertices, "
          f"{len(mesh.faces)} faces; peak GPU {torch.cuda.max_memory_allocated() / 2**30:.1f} GB")
    mesh.export(out)


if __name__ == "__main__":
    main()

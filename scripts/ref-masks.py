#!/usr/bin/env python3
"""Cut the outlines out of a concept sheet, for `fit` to compare a model with.

    scripts/ref-masks.py art/concepts/walker.jpg     # -> art/ref/walker_{front,left,back,three}.png
    scripts/ref-masks.py art/concepts/walker.jpg --check   # also writes art/ref/walker_check.png
    scripts/ref-masks.py art/concepts/runner.jpg --views front,right,back,three
    scripts/ref-masks.py art/concepts/crawler.jpg --dark 35

A sheet is one row of four panels, as the concept sheets are drawn: front,
left side (facing the picture's left), back, and three-quarter; `--views`
names them otherwise, as `right` for a side view facing the picture's right
(the names are `fit`'s views, `src/debug/showgun.rs`). Each figure
stands on a plain gray backdrop that brightens toward the floor, so the
backdrop is measured row by row from the panel's edges and anything that
differs from it, in brightness or in color, is the figure. Holes are filled,
specks dropped, and the mask cropped to the figure. `--check` paints the masks
over the sheet to look at, since a light shirt on a light backdrop can come
out with a bite missing. A neutral pixel counts as figure only well below the
backdrop's brightness, so the floor's shadow doesn't; `--dark 35` (instead of
60) keeps a figure's black parts, for a sheet whose shadows are faint.

Panels are cut at the emptiest columns near each quarter, since a big
figure's arm can reach past its quarter.

Needs Pillow and NumPy.
"""

import sys
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

VIEWS = ["front", "left", "back", "three"]
ROOT = Path(__file__).resolve().parent.parent


def backdrop(lum, sat):
    """The backdrop's brightness on each row, from the sheet's side edges (a
    figure's arms can reach its own panel's edges, but not the sheet's)."""
    edge = np.concatenate([lum[:, :8], lum[:, -8:]], axis=1)
    gray = np.concatenate([sat[:, :8], sat[:, -8:]], axis=1) < 10
    rows = np.array(
        [np.median(e[g]) if g.any() else np.nan for e, g in zip(edge, gray)]
    )
    rows = np.where(np.isnan(rows), np.nanmedian(rows), rows)
    # A running median ignores an arm that reaches the panel's edge.
    k = 81
    padded = np.pad(rows, k // 2, mode="edge")
    return np.array([np.median(padded[i : i + k]) for i in range(len(rows))])


def grow(mask, r):
    out = mask.copy()
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            out |= np.roll(np.roll(mask, dy, 0), dx, 1)
    return out


def largest(mask):
    """Only the biggest connected piece: the figure, not stray specks."""
    h, w = mask.shape
    seen = np.zeros_like(mask)
    best = None
    for y, x in zip(*np.nonzero(mask)):
        if seen[y, x]:
            continue
        piece, todo = [], deque([(y, x)])
        seen[y, x] = True
        while todo:
            cy, cx = todo.popleft()
            piece.append((cy, cx))
            for ny, nx in ((cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)):
                if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    todo.append((ny, nx))
        if best is None or len(piece) > len(best):
            best = piece
    out = np.zeros_like(mask)
    if best:
        ys, xs = zip(*best)
        out[list(ys), list(xs)] = True
    return out


def raw(pixels, back, dark):
    """Every pixel that differs from the backdrop. The backdrop is a clean
    neutral gray. The figure is lighter than it, or tinted, or darker and
    tinted; the soft floor shadow is darker but neutral, so a neutral pixel
    counts only `dark` or more below the backdrop."""
    lum = pixels.mean(-1)
    sat = pixels.max(-1) - pixels.min(-1)
    diff = lum - back[:, None]
    return (sat > 6) | (diff > 6) | ((diff < -6) & (sat > 4)) | (diff < -dark)


def figure(panel, back, dark):
    fig = raw(panel, back, dark)
    # Close small gaps (a step out and back in), then fill every hole the
    # backdrop can't reach from the panel's border.
    fig = ~grow(~grow(fig, 1), 1)
    img = Image.fromarray((fig * 255).astype(np.uint8)).copy()
    h, w = fig.shape
    border = [(x, 0) for x in range(0, w, 3)] + [(x, h - 1) for x in range(0, w, 3)]
    border += [(0, y) for y in range(0, h, 3)] + [(w - 1, y) for y in range(0, h, 3)]
    for xy in border:
        if img.getpixel(xy) == 0:
            ImageDraw.floodfill(img, xy, 128)
    return largest(np.asarray(img) != 128)


def splits(mask, n):
    """Where to cut a row of `n` figures into panels: in the emptiest
    columns near each even split, since a big figure's arm can reach past
    its quarter of the sheet."""
    w = mask.shape[1]
    filled = mask.sum(0)
    cuts = [0]
    for i in range(1, n):
        lo, hi = int((i - 0.3) * w / n), int((i + 0.3) * w / n)
        window = filled[lo:hi]
        # The middle of the emptiest stretch.
        best = np.flatnonzero(window == window.min())
        runs = np.split(best, np.flatnonzero(np.diff(best) > 1) + 1)
        run = max(runs, key=len)
        cuts.append(lo + int(run[len(run) // 2]))
    return cuts + [w]


def main():
    argv = sys.argv[1:]
    views = VIEWS
    dark = 60.0
    if "--dark" in argv:
        i = argv.index("--dark")
        dark = float(argv[i + 1])
        del argv[i : i + 2]
    if "--views" in argv:
        i = argv.index("--views")
        views = argv[i + 1].split(",")
        del argv[i : i + 2]
    args = [a for a in argv if not a.startswith("--")]
    if len(args) != 1 or len(views) != len(VIEWS):
        sys.exit(__doc__)
    sheet = Path(args[0])
    kind = sheet.stem
    pixels = np.asarray(Image.open(sheet).convert("RGB")).astype(float)
    h, w, _ = pixels.shape
    out = ROOT / "art" / "ref"
    out.mkdir(parents=True, exist_ok=True)
    check = []
    rows = pixels[4 : h - 4]
    back = backdrop(rows.mean(-1), rows.max(-1) - rows.min(-1))
    cuts = splits(raw(rows, back, dark), len(views))
    for i, view in enumerate(views):
        panel = rows[:, cuts[i] : cuts[i + 1]]
        fig = figure(panel, back, dark)
        ys, xs = np.nonzero(fig)
        crop = fig[ys.min() : ys.max() + 1, xs.min() : xs.max() + 1]
        path = out / f"{kind}_{view}.png"
        Image.fromarray((crop * 255).astype(np.uint8)).save(path)
        print(f"{path.relative_to(ROOT)}  {crop.shape[1]}x{crop.shape[0]}")
        shade = panel.copy()
        shade[~fig] *= 0.3
        shade[fig] = shade[fig] * 0.5 + np.array([255, 60, 40]) * 0.5
        check.append(shade)
    if "--check" in argv:
        path = out / f"{kind}_check.png"
        sheet = np.concatenate(check, axis=1)
        sheet[:, np.cumsum([c.shape[1] for c in check])[:-1]] = [80, 160, 255]
        Image.fromarray(sheet.astype(np.uint8)).save(path)
        print(f"{path.relative_to(ROOT)}  (look at it)")


if __name__ == "__main__":
    main()

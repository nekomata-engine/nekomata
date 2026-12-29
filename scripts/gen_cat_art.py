# Regenerates Nekomata's two-tailed cat pixel art (icon, card logo, example sprites): `just cat-art` (python3 scripts/gen_cat_art.py)
"""Two-tailed cat (nekomata) pixel art for the engine and docs.

Everything is drawn from the hand-authored masks and glyphs below, using
the Pico-8 palette the engine ships with, and upscaled with
nearest-neighbour only. Requires Pillow (`pip install pillow`).

Writes (dimensions/format/mode match what the engine and docs expect):

- assets/icon.png               16x16 RGBA, default window icon
                                (include_bytes! in src/icon.rs; scaled
                                to 16..256 and packed into .icns)
- docs/images/card-logo.png     776x258 RGBA, README banner
- docs/images/org-avatar.png    500x500 RGB, GitHub organization avatar
                                (uploaded by hand: GitHub has no API)
- editors/vscode/icon.png       256x256 RGBA, the VS Code plug-in's icon
- examples/sprites.png          32x16 RGBA, tiles 1-2 (happy/dazed cat)
- examples/animation/sprites.png  the same sheet, for the animation example
- examples/stress_test/sprites.png  the same sheet, for the stress test
- examples/spr/sprites.png      tiles 1-2 (cat, robo-cat ship) patched
- examples/pico8/sprites.png    in place; the rest of each sheet is kept

Run from anywhere; paths resolve from the repository root. Re-running
is idempotent.
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent

# Pico-8 palette subset (same RGB values as gfx.COLOR_*).
CLEAR = (0, 0, 0, 0)
NAVY = (29, 43, 83, 255)
PEACH = (255, 204, 170, 255)
RED = (255, 0, 77, 255)
PINK = (255, 119, 168, 255)
CREAM = (255, 241, 232, 255)
BLACK = (0, 0, 0, 255)
LIGHT_GRAY = (194, 195, 199, 255)
DARK_GRAY = (95, 87, 79, 255)
BLUE = (41, 173, 255, 255)

# Silhouette of a sitting cat seen from the front-left, with its two
# tails rising behind it. '#' is filled; the outline is derived from the
# mask (any filled pixel touching an empty one or the edge), so gaps of
# one empty column keep the tails visibly separate.
CAT_MASK = [
    "#.....#..#....#.",
    "##...##.###..###",
    "#######.###..###",
    "#######.###..###",
    "#######..###.###",
    "#######..######.",
    "#######...####..",
    "#######...###...",
    ".#####....###...",
    ".######...###...",
    ".#######.###....",
    "############....",
    "###########.....",
    "##########......",
    "##########......",
    ".########.......",
]

# Face/detail overlay on top of the outlined silhouette. Letters map to
# FEATURE colours; '.' leaves the base pixel alone.
CAT_FACE_HAPPY = [
    "................",
    "................",
    ".r...r..........",
    "................",
    "..o.o...........",
    "...n............",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "....o...........",
    "....o...........",
    "....o...........",
    "................",
]


def with_rows(base, rows):
    """Copy of a face `base` with the given {row index: row} replaced."""
    return [rows.get(y, row) for y, row in enumerate(base)]


# The happy face with wide eyes and an open mouth.
CAT_FACE_DAZED = with_rows(
    CAT_FACE_HAPPY,
    {
        4: ".oo.oo..........",
        6: "...o............",
    },
)


def outline(mask, fill, edge):
    """Render a '#' mask: edge pixels in `edge`, interior in `fill`."""
    h, w = len(mask), len(mask[0])
    img = Image.new("RGBA", (w, h), CLEAR)

    def filled(x, y):
        return 0 <= x < w and 0 <= y < h and mask[y][x] == "#"

    for y in range(h):
        for x in range(w):
            if not filled(x, y):
                continue
            border = not all(
                filled(x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))
            )
            img.putpixel((x, y), edge if border else fill)
    return img


def overlay(img, layer, colours):
    for y, row in enumerate(layer):
        for x, ch in enumerate(row):
            if ch != ".":
                img.putpixel((x, y), colours[ch])
    return img


def cat(face, fill=PEACH, edge=NAVY, colours=None):
    colours = colours or {"o": NAVY, "r": RED, "n": PINK}
    return overlay(outline(CAT_MASK, fill, edge), face, colours)


def upscale(img, k):
    return img.resize((img.width * k, img.height * k), Image.NEAREST)


# --- pixel font (5x7, lowercase on a 5-row x-height) -------------------

GLYPHS = {
    "N": ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
    "e": [".....", ".....", ".###.", "#...#", "#####", "#....", ".###."],
    "k": ["#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#."],
    "o": [".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###."],
    "m": [".....", ".....", "##.#.", "#.#.#", "#.#.#", "#.#.#", "#.#.#"],
    "a": [".....", ".....", ".###.", "....#", ".####", "#...#", ".####"],
    "t": [".#...", ".#...", "####.", ".#...", ".#...", ".#..#", "..##."],
    "R": ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
    "A": [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
    "P": ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
    "I": ["###", ".#.", ".#.", ".#.", ".#.", ".#.", "###"],
    "D": ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
    "2": [".###.", "#...#", "....#", "..##.", ".#...", "#....", "#####"],
    "G": [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###."],
    "M": ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
    "E": ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
    "V": ["#...#", "#...#", "#...#", "#...#", ".#.#.", ".#.#.", "..#.."],
    " ": ["..", "..", "..", "..", "..", "..", ".."],
}


def text_width(s, k):
    return sum((len(GLYPHS[c][0]) + 1) * k for c in s) - k


def draw_text(draw, s, x, y, k, colour):
    for c in s:
        g = GLYPHS[c]
        for gy, row in enumerate(g):
            for gx, ch in enumerate(row):
                if ch == "#":
                    draw.rectangle(
                        (x + gx * k, y + gy * k, x + gx * k + k - 1, y + gy * k + k - 1),
                        fill=colour,
                    )
        x += (len(g[0]) + 1) * k


# --- outputs -----------------------------------------------------------


def icon():
    return cat(CAT_FACE_HAPPY)


def example_sheet():
    sheet = Image.new("RGBA", (32, 16), CLEAR)
    sheet.paste(cat(CAT_FACE_HAPPY), (0, 0))
    sheet.paste(cat(CAT_FACE_DAZED), (16, 0))
    return sheet


def white_cat():
    return cat(CAT_FACE_HAPPY, fill=CREAM, edge=BLACK, colours={"o": BLACK, "r": PINK, "n": PINK})


def robo_cat():
    # Grey mech cat with a blue cockpit window, used as the "ship".
    img = cat(CAT_FACE_HAPPY, fill=LIGHT_GRAY, edge=BLACK, colours={"o": DARK_GRAY, "r": RED, "n": DARK_GRAY})
    d = ImageDraw.Draw(img)
    d.rectangle((3, 10, 7, 13), fill=DARK_GRAY)
    d.rectangle((4, 11, 6, 12), fill=BLUE)
    return img


def patch_sheet(path):
    sheet = Image.open(path).convert("RGBA")
    for x in range(32):
        for y in range(16):
            sheet.putpixel((x, y), CLEAR)
    sheet.paste(white_cat(), (0, 0))
    sheet.paste(robo_cat(), (16, 0))
    return sheet


def card_logo():
    w, h = 776, 258
    card = Image.new("RGBA", (w, h), CLEAR)
    d = ImageDraw.Draw(card)
    # Stepped (pixel) rounded rectangle, same footprint as the old card.
    x0, y0, x1, y1, step = 25, 23, 757, 237, 6
    corner = [6, 4, 2, 1, 1, 0]  # inset in `step`-px units per row band
    for i, inset in enumerate(corner):
        top, bot = y0 + i * step, y1 - i * step
        d.rectangle((x0 + inset * step, top, x1 - inset * step, top + step - 1), fill=CREAM)
        d.rectangle((x0 + inset * step, bot - step + 1, x1 - inset * step, bot), fill=CREAM)
    d.rectangle((x0, y0 + len(corner) * step, x1, y1 - len(corner) * step), fill=CREAM)

    k = 9
    logo = upscale(icon(), k)
    card.alpha_composite(logo, (78, (h - logo.height) // 2))

    title, tk = "Nekomata", 9
    sub, sk = "RAPID 2D GAME DEV", 4
    gap = 30
    tx = 262
    ty = (h - (7 * tk + gap + 7 * sk)) // 2
    draw_text(d, title, tx, ty, tk, NAVY)
    draw_text(d, sub, tx, ty + 7 * tk + gap, sk, NAVY)
    return card


def org_avatar():
    # The icon on the banner's cream with a 2 px margin, upscaled 25x.
    # Opaque, since GitHub flattens avatars onto its own background.
    grid = Image.new("RGBA", (20, 20), CREAM)
    grid.alpha_composite(icon(), (2, 2))
    return upscale(grid, 25).convert("RGB")


def main():
    outputs = {
        "assets/icon.png": icon(),
        "examples/sprites.png": example_sheet(),
        "examples/animation/sprites.png": example_sheet(),
        "examples/stress_test/sprites.png": example_sheet(),
        "examples/spr/sprites.png": patch_sheet(ROOT / "examples/spr/sprites.png"),
        "examples/pico8/sprites.png": patch_sheet(ROOT / "examples/pico8/sprites.png"),
        "docs/images/card-logo.png": card_logo(),
        "docs/images/org-avatar.png": org_avatar(),
        "editors/vscode/icon.png": upscale(icon(), 16),
    }
    for rel, img in outputs.items():
        img.save(ROOT / rel, optimize=True)
        print(f"wrote {rel} {img.size[0]}x{img.size[1]}")


if __name__ == "__main__":
    main()

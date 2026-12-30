# Regenerates every picture of the nekomata cat (icon, logos, vector drawings, 3D model, example sprites): `just cat-art` (python3 scripts/gen_cat_art.py)
"""The nekomata cat's files, for the engine, its docs and the website.

What the cat looks like is in `scripts/cat_design.py`: change it there, and
run this again. Pixel art is upscaled with nearest-neighbour only. Requires
Pillow (`pip install pillow`).

Writes (dimensions/format/mode match what the engine and docs expect):

- assets/icon.png               16x16 RGBA, default window icon
                                (include_bytes! in src/icon.rs; scaled
                                to 16..256 and packed into .icns)
- docs/images/card-logo.png     776x258 RGBA, README banner on a light page
- docs/images/card-logo-dark.png  the same, on a dark page
- docs/images/org-avatar.png    500x500 RGB, GitHub organization avatar
                                (uploaded by hand: GitHub has no API)
- docs/cat/                     the cat to use elsewhere, in both coats: the
                                sprite, the vector drawing, the polygons, the
                                silhouette and the 3D model (.obj with .mtl)
- editors/vscode/icon.png       256x256 RGBA, the VS Code plug-in's icon
- examples/sprites.png          32x16 RGBA, tiles 1-2 (cat, eyes shut)
- examples/animation/sprites.png  the same sheet, for the animation example
- examples/stress_test/sprites.png  the same sheet, for the stress test
- examples/cube/sprites.png     32x32 RGBA, the head in a frame, a texture
- examples/spr/sprites.png      tiles 1-2 (cat, robo-cat ship) patched
- examples/pico8/sprites.png    in place; the rest of each sheet is kept
- site/src/art/cat-ginger.png   16x16 RGBA, the website's logo and tab icon

Run from anywhere; paths resolve from the repository root. Re-running
is idempotent.
"""

from pathlib import Path

import cat_design as design
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent

CLEAR = (0, 0, 0, 0)
NAVY = (29, 43, 83, 255)
CREAM = (255, 241, 232, 255)

# The example games use the Pico-8 palette, and palette edits only recolor
# pixels of the palette. So their cats wear the Pico-8 coats.
YELLOW = "#ffec27"
ROBOT = design.Coat("#5f574f", "#c2c3c7", "#5f574f", "#fff1e8", "#5f574f", "#ff004d", "#fff1e8")
ROBOT_WINDOW = ("#5f574f", "#29adff")


def rgba(colour):
    return CLEAR if colour is None else (*bytes.fromhex(colour[1:]), 255)


def cat(coat, face=None):
    return image(design.sprite(coat, face))


def image(rows):
    img = Image.new("RGBA", (len(rows[0]), len(rows)), CLEAR)
    img.putdata([rgba(colour) for row in rows for colour in row])
    return img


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
    return cat(design.GINGER)


def example_sheet():
    sheet = Image.new("RGBA", (32, 16), CLEAR)
    # It looks to the right, so that a flip shows.
    sheet.paste(cat(design.GINGER_PICO8, design.LOOKS_RIGHT), (0, 0))
    sheet.paste(cat(design.GINGER_PICO8, design.EYES_SHUT), (16, 0))
    return sheet


def cube_texture():
    # A framed picture, so that the edges of the cube show.
    img = Image.new("RGBA", (32, 32), rgba("#000000"))
    d = ImageDraw.Draw(img)
    d.rectangle((1, 1, 30, 30), fill=rgba(design.GINGER_PICO8.mark))
    d.rectangle((2, 2, 29, 29), fill=NAVY)
    img.alpha_composite(image(design.head_sprite(design.GINGER_PICO8)), (0, 5))
    return img


def robo_cat():
    # Grey mech cat with a blue cockpit window, used as the "ship".
    img = cat(ROBOT, design.LOOKS_RIGHT)
    d = ImageDraw.Draw(img)
    frame, glass = (rgba(colour) for colour in ROBOT_WINDOW)
    d.rectangle((6, 10, 9, 13), fill=frame)
    d.rectangle((7, 11, 8, 12), fill=glass)
    return img


def patch_sheet(path, coat):
    sheet = Image.open(path).convert("RGBA")
    sheet.paste(cat(coat), (0, 0))
    sheet.paste(robo_cat(), (16, 0))
    return sheet


def card_logo(coat, paper, ink):
    w, h = 776, 258
    card = Image.new("RGBA", (w, h), CLEAR)
    d = ImageDraw.Draw(card)
    # Stepped (pixel) rounded rectangle, same footprint as the old card.
    x0, y0, x1, y1, step = 25, 23, 757, 237, 6
    corner = [6, 4, 2, 1, 1, 0]  # inset in `step`-px units per row band
    for i, inset in enumerate(corner):
        top, bot = y0 + i * step, y1 - i * step
        d.rectangle((x0 + inset * step, top, x1 - inset * step, top + step - 1), fill=paper)
        d.rectangle((x0 + inset * step, bot - step + 1, x1 - inset * step, bot), fill=paper)
    d.rectangle((x0, y0 + len(corner) * step, x1, y1 - len(corner) * step), fill=paper)

    k = 9
    logo = upscale(cat(coat), k)
    card.alpha_composite(logo, (78, (h - logo.height) // 2))

    title, tk = "Nekomata", 9
    sub, sk = "RAPID 2D GAME DEV", 4
    gap = 30
    tx = 262
    ty = (h - (7 * tk + gap + 7 * sk)) // 2
    draw_text(d, title, tx, ty, tk, ink)
    draw_text(d, sub, tx, ty + 7 * tk + gap, sk, ink)
    return card


def org_avatar():
    # The icon on the dark banner's navy with a 2 px margin, upscaled 25x.
    # Opaque, since GitHub flattens avatars onto its own background.
    grid = Image.new("RGBA", (20, 20), NAVY)
    grid.alpha_composite(icon(), (2, 2))
    return upscale(grid, 25).convert("RGB")


def obj(coat, name):
    """The 3D model as Wavefront .obj and .mtl: y up, the feet on the ground."""
    colours, points, faces = {}, {}, {}
    for *corners, colour in design.mesh(coat):
        material = colours.setdefault(colour, f"color_{colour[1:]}")
        ids = []
        for x, y, z in corners:
            line = f"v {x - design.MIDDLE + 0:.3f} {15.8 - y + 0:.3f} {z + 0:.3f}"
            ids.append(points.setdefault(line, len(points) + 1))
        # Turning y over turns each triangle over too.
        faces.setdefault(material, []).append("f {} {} {}".format(*ids[::-1]))
    model = ["# The nekomata cat, made by scripts/gen_cat_art.py", f"mtllib {name}.mtl", *points]
    for material, lines in faces.items():
        model += [f"usemtl {material}", *lines]
    materials = []
    for colour, material in colours.items():
        r, g, b = (v / 255 for v in rgba(colour)[:3])
        materials.append(f"newmtl {material}\nKd {r:.4f} {g:.4f} {b:.4f}")
    return "\n".join(model) + "\n", "\n".join(materials) + "\n"


def cat_files(coat, name):
    model, materials = obj(coat, name)
    return {
        f"docs/cat/{name}.svg": design.svg(coat),
        f"docs/cat/{name}-polygons.svg": design.svg(coat, "polygons"),
        f"docs/cat/{name}.obj": model,
        f"docs/cat/{name}.mtl": materials,
    }


def main():
    # The spr example has a blue background, where a blue flame would be lost.
    on_blue = design.with_flame(design.DARK_BLUE_PICO8, YELLOW)
    images = {
        "assets/icon.png": icon(),
        "examples/sprites.png": example_sheet(),
        "examples/animation/sprites.png": example_sheet(),
        "examples/stress_test/sprites.png": example_sheet(),
        "examples/cube/sprites.png": cube_texture(),
        "examples/spr/sprites.png": patch_sheet(ROOT / "examples/spr/sprites.png", on_blue),
        "examples/pico8/sprites.png": patch_sheet(ROOT / "examples/pico8/sprites.png", design.GINGER_PICO8),
        "docs/images/card-logo.png": card_logo(design.DARK_BLUE, CREAM, NAVY),
        "docs/images/card-logo-dark.png": card_logo(design.GINGER, NAVY, CREAM),
        "docs/images/org-avatar.png": org_avatar(),
        "docs/cat/cat-ginger.png": cat(design.GINGER),
        "docs/cat/cat-dark-blue.png": cat(design.DARK_BLUE),
        "editors/vscode/icon.png": upscale(icon(), 16),
        "site/src/art/cat-ginger.png": icon(),
    }
    texts = {
        **cat_files(design.GINGER, "cat-ginger"),
        **cat_files(design.DARK_BLUE, "cat-dark-blue"),
        "docs/cat/cat-silhouette.svg": design.svg(design.DARK_BLUE, "silhouette"),
    }
    for rel, img in images.items():
        (ROOT / rel).parent.mkdir(parents=True, exist_ok=True)
        img.save(ROOT / rel, optimize=True)
        print(f"wrote {rel} {img.size[0]}x{img.size[1]}")
    for rel, text in texts.items():
        (ROOT / rel).write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {rel}")


if __name__ == "__main__":
    main()

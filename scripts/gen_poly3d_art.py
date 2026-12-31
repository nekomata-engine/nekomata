# Regenerates the art of the poly3d library's demo: python3 scripts/gen_poly3d_art.py
"""The race track's map, the karts, the room's walls and the rest of the poly3d demo's art.

Requires Pillow (`pip install pillow`). Reads the track's points from
site/community/libraries/poly3d/scenes/track.lua, so the road is drawn where
the game drives. The cats come from cat_design.py. Writes, in the same library's folder:

- palette.png         Pico-8's 16 colors, then 16 more for the race and 16 for the room
- sprites.png         32x32 cells, 8 in a row: 4 karts seen from 9 sides each
                      (from behind, then turning right until from the front),
                      a puff of dust, a tile of water, a bush, then for the
                      room a crate, a block of stone and 3 frames of a fire
- images/track.png    the island from above, 4 pixels per unit
- images/hills.png    the horizon, which repeats sideways
- images/palm.png
- images/wall.png, wall_moss.png, wall_cat.png, slabs.png, pillar.png,
  gate.png            the room, 8 pixels per unit
- models/cat.lua      the golden statue, a mesh

Run from anywhere. Running it again changes nothing.
"""

import math
import random
import re
from pathlib import Path

from PIL import Image, ImageDraw

import cat_design

ROOT = Path(__file__).resolve().parent.parent
LIBRARY = ROOT / "site/community/libraries/poly3d"

PICO8 = """000000 1d2b53 7e2553 008751 ab5236 5f574f c2c3c7 fff1e8
           ff004d ffa300 ffec27 00e436 29adff 83769c ff77a8 ffccaa""".split()
RACE = {
    "grass": "5cc04e", "grass_dark": "4fb14a", "tuft": "3a9a47", "sand": "f7dca0",
    "sand_dark": "e3bd7c", "water": "2b8fe0", "water_light": "5fb8f5", "road": "77727f",
    "road_dark": "6b6673", "haze": "cdeaff", "far_hill": "8fbce8", "near_hill": "5f97c9",
    "leaf_dark": "1f7a44", "red_dark": "b3123f", "blue_dark": "1660b8", "foam": "a8dcff",
}
ROOM = {
    "stone": "7a7488", "stone_light": "9d97a6", "stone_dark": "5a5468", "gap": "37324a",
    "moss": "6d9444", "moss_dark": "46693f", "slab": "6e7a86", "slab_light": "8b98a1",
    "gold": "f5b82e", "gold_light": "fff0a0", "gold_dark": "b06a1c",
    # What the light of the fires multiplies the stone with, after white and peach.
    "light_3": "d6aa9e", "light_4": "ad8fa6", "light_5": "887da8", "light_6": "68628f",
    "night": "0c0a18",
}
NAMES = "black navy purple green brown gray silver white red orange yellow lime blue indigo pink peach".split()
COLORS = dict(zip(NAMES, PICO8)) | RACE | ROOM


def rgb(name):
    return tuple(int(COLORS[name][i:i + 2], 16) for i in (0, 2, 4))


def rgba(name):
    return (*rgb(name), 255)


def save(image, path):
    """As few bytes as it takes: a PNG with a table of its own colors."""
    path = LIBRARY / path
    path.parent.mkdir(exist_ok=True)
    image = image.convert("RGBA")
    colors = sorted({p for _, p in image.getcolors(1 << 24)}, key=lambda p: (p[3], p))
    numbers = {p: i for i, p in enumerate(colors)}
    indexed = Image.new("P", image.size)
    indexed.putdata([numbers[p] for p in image.get_flattened_data()])
    indexed.putpalette([c for p in colors for c in p[:3]])
    clear = {"transparency": 0} if colors[0][3] == 0 else {}
    indexed.save(path, optimize=True, **clear)
    print(path.relative_to(LIBRARY), path.stat().st_size, "bytes")


# --------------------------------------------------------------------- palette

def palette():
    image = Image.new("RGB", (16, 3))
    image.putdata([rgb(name) for name in COLORS])
    image.save(LIBRARY / "palette.png", optimize=True)


# ----------------------------------------------------------------------- track

SIZE, SCALE = 1024, 4  # pixels, and pixels per unit
ROAD, KERB = 9, 1.5    # half the road's width and the kerb beside it, in units


def track_points():
    text = (LIBRARY / "scenes/track.lua").read_text()
    return [(float(x), float(z)) for x, z in re.findall(r"\{ *(-?[\d.]+), *(-?[\d.]+) *\}", text)]


def curve(points, steps):
    """A smooth closed line through the points (Catmull-Rom)."""
    n = len(points)
    for i in range(n):
        a, b, c, d = (points[(i + k) % n] for k in (-1, 0, 1, 2))
        for s in range(steps):
            t = s / steps
            yield tuple(
                (2 * q + (r - p) * t + (2 * p - 5 * q + 4 * r - s_) * t**2 + (3 * q - p - 3 * r + s_) * t**3) / 2
                for p, q, r, s_ in zip(a, b, c, d)
            )


def track():
    random.seed(3)
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    def pixel(x, z):
        return SIZE / 2 + x * SCALE, SIZE / 2 - z * SCALE

    # The island: sand, then grass in a soft checkerboard.
    def coast(inset):
        points = []
        for i in range(360):
            a = math.radians(i)
            wave = 6 * math.sin(3 * a + 1) + 4 * math.sin(7 * a) + 2 * math.sin(13 * a + 2)
            square = 1 / max(abs(math.cos(a)), abs(math.sin(a)))
            reach = (112 * (0.55 * min(square, 1.35) + 0.45) + wave * 0.6 - inset)
            points.append(pixel(max(-127, min(127, reach * math.cos(a))), max(-127, min(127, reach * math.sin(a)))))
        return points

    draw.polygon(coast(-1.5), fill=rgba("foam"))
    draw.polygon(coast(0), fill=rgba("sand_dark"))
    draw.polygon(coast(1.5), fill=rgba("sand"))
    grass = Image.new("1", image.size)
    ImageDraw.Draw(grass).polygon(coast(9), fill=1)
    checks = Image.new("RGBA", image.size, rgba("grass"))
    draw_checks = ImageDraw.Draw(checks)
    for y in range(0, SIZE, 32):
        for x in range(0, SIZE, 32):
            if (x + y) % 64:
                draw_checks.rectangle((x, y, x + 31, y + 31), fill=rgba("grass_dark"))
    for _ in range(1500):
        x, y = random.randrange(SIZE), random.randrange(SIZE)
        draw_checks.line((x, y, x + 1, y - 2), fill=rgba("tuft"))
        draw_checks.line((x + 3, y, x + 3, y - 1), fill=rgba("tuft"))
    image.paste(checks, mask=grass)

    # The road: kerbs in blocks, a white line, and a surface with tyre marks.
    line = list(curve(track_points(), 24))
    lengths = [0.0]
    for a, b in zip(line, line[1:] + line[:1]):
        lengths.append(lengths[-1] + math.dist(a, b))
    blocks = round(lengths[-1] / 4 / 2) * 2  # an even number of 4 units each
    dots = []
    for (x, z), (next_x, next_z), along in zip(line, line[1:] + line[:1], lengths):
        for k in range(4):
            dots.append((x + (next_x - x) * k / 4, z + (next_z - z) * k / 4, along / lengths[-1]))

    def trail(radius, color):
        for x, z, along in dots:
            px, py = pixel(x, z)
            r = radius * SCALE
            fill = color(along) if callable(color) else color
            draw.ellipse((px - r, py - r, px + r, py + r), fill=rgba(fill))

    # Blocks drawn one after the other as round dots would run into each other,
    # so each kerb is a line of its own beside the road.
    trail(ROAD + KERB, "white")
    n = len(dots)
    for i, (x, z, along) in enumerate(dots):
        ahead_x, ahead_z, _ = dots[(i + 2) % n]
        back_x, back_z, _ = dots[i - 2]
        length = math.dist((ahead_x, ahead_z), (back_x, back_z))
        side_x, side_z = (ahead_z - back_z) / length, -(ahead_x - back_x) / length
        if int(along * blocks) % 2 == 0:
            reach = ROAD + KERB + 0.4
            draw.line((*pixel(x - side_x * reach, z - side_z * reach), *pixel(x + side_x * reach, z + side_z * reach)),
                      fill=rgba("red"), width=5)
    trail(ROAD, "white")
    trail(ROAD - 0.6, "road")
    for i, (x, z, along) in enumerate(dots):
        ahead_x, ahead_z, _ = dots[(i + 1) % n]
        length = math.dist((ahead_x, ahead_z), (x, z)) or 1
        side_x, side_z = (ahead_z - z) / length, -(ahead_x - x) / length
        for side in (-4.2, 4.2):
            px, py = pixel(x + side_x * side, z + side_z * side)
            draw.ellipse((px - 5, py - 5, px + 5, py + 5), fill=rgba("road_dark"))
        if int(along * blocks) % 3 == 0:
            px, py = pixel(x, z)
            draw.ellipse((px - 1, py - 1, px + 1, py + 1), fill=rgba("silver"))

    # The start, across the first point. The road goes straight up there.
    x, z = track_points()[0]
    left, top = pixel(x - ROAD + 0.75, z + 2)
    for row in range(4):
        for column in range(int((ROAD - 0.75) * 2)):
            px, py = left + column * 4, top + row * 4
            draw.rectangle((px, py, px + 3, py + 3), fill=rgba("black" if (row + column) % 2 else "white"))
    save(image, "images/track.png")


# --------------------------------------------------------------------- sprites

CELL, FINE = 32, 8  # a cell's pixels, and how many times finer it's drawn first


def kart(body, body_dark, angle):
    """A kart of boxes and a ball, turned to the right by `angle` and seen from a little above."""
    size = CELL * FINE
    colors = [[None] * size for _ in range(size)]
    depths = [[1e9] * size for _ in range(size)]
    sin, cos, tilt = math.sin(angle), math.cos(angle), 0.3
    unit = 9.6 * FINE

    def view(x, y, z):
        x, z = x * cos + z * sin, z * cos - x * sin
        return (x, y * math.cos(tilt) + z * math.sin(tilt), z * math.cos(tilt) - y * math.sin(tilt))

    def put(px, py, depth, color):
        if 0 <= px < size and 0 <= py < size and depth < depths[py][px]:
            depths[py][px], colors[py][px] = depth, color

    def box(x, y, z, w, h, d, light, dark):
        for axis, sign in ((0, -1), (0, 1), (1, 1), (2, -1), (2, 1)):
            normal = [0, 0, 0]
            normal[axis] = sign
            if view(*normal)[2] >= 0:
                continue
            half = [w / 2, h / 2, d / 2]
            u_axis, v_axis = [a for a in range(3) if a != axis]
            steps_u, steps_v = int(half[u_axis] * 2 * unit * 1.5) + 1, int(half[v_axis] * 2 * unit * 1.5) + 1
            from_behind = axis == 2 and sign < 0
            shade = light if axis == 1 or (from_behind and light != "gray") else dark
            for i in range(steps_u + 1):
                for j in range(steps_v + 1):
                    at = [x, y, z]
                    at[axis] += sign * half[axis]
                    at[u_axis] += (i / steps_u * 2 - 1) * half[u_axis]
                    at[v_axis] += (j / steps_v * 2 - 1) * half[v_axis]
                    vx, vy, vz = view(*at)
                    put(int(size / 2 + vx * unit), int(size - 5.5 * FINE - vy * unit), vz, shade)

    def ball(x, y, z, radius, light, dark):
        for i in range(-90, 91, 1):
            for j in range(0, 360, 1):
                a, b = math.radians(i), math.radians(j)
                nx, ny, nz = math.cos(a) * math.sin(b), math.sin(a), math.cos(a) * math.cos(b)
                vx, vy, vz = view(x + nx * radius, y + ny * radius, z + nz * radius)
                shade = "navy" if nz > 0.45 and -0.35 < ny < 0.35 else light if ny > -0.25 else dark
                if ny > 0.75 and abs(nx) < 0.25:
                    shade = "white"
                put(int(size / 2 + vx * unit), int(size - 5.5 * FINE - vy * unit), vz, shade)

    for side in (-1, 1):
        box(side * 1.0, 0.42, -0.85, 0.5, 0.84, 0.84, "gray", "black")
        box(side * 0.9, 0.34, 0.95, 0.4, 0.68, 0.68, "gray", "black")
        box(side * 0.5, 0.62, -1.38, 0.22, 0.22, 0.3, "silver", "gray")  # exhausts
    box(0, 0.42, 0, 1.4, 0.34, 2.3, body, body_dark)
    box(0, 0.5, 1.35, 0.9, 0.3, 0.7, body, body_dark)
    box(0, 0.42, 1.75, 1.9, 0.16, 0.3, "white", "silver")  # the front bumper
    box(0, 0.85, -0.95, 1.3, 0.6, 0.4, "silver", "gray")   # the engine
    box(0, 0.95, -0.35, 0.85, 0.75, 0.55, "white", "silver")
    ball(0, 1.72, -0.3, 0.6, body, body_dark)

    cell = Image.new("RGBA", (CELL, CELL), (0, 0, 0, 0))
    for y in range(CELL):
        for x in range(CELL):
            seen = [colors[y * FINE + i][x * FINE + j] for i in range(FINE) for j in range(FINE)]
            solid = [c for c in seen if c]
            if len(solid) * 2 >= len(seen):
                cell.putpixel((x, y), rgba(max(sorted(set(solid)), key=solid.count)))
    return outlined(cell)


def outlined(cell):
    result = cell.copy()
    for y in range(cell.height):
        for x in range(cell.width):
            around = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            if cell.getpixel((x, y))[3] == 0 and any(
                0 <= a < cell.width and 0 <= b < cell.height and cell.getpixel((a, b))[3] for a, b in around
            ):
                result.putpixel((x, y), rgba("black"))
    return result


def puff():
    cell = Image.new("RGBA", (CELL, CELL), (0, 0, 0, 0))
    draw = ImageDraw.Draw(cell)
    for x, y, r, color in ((11, 22, 8, "silver"), (21, 21, 9, "silver"), (15, 14, 8, "silver"),
                           (11, 20, 6, "white"), (20, 18, 7, "white"), (15, 12, 6, "white")):
        draw.ellipse((x - r, y - r, x + r, y + r), fill=rgba(color))
    return cell


def water():
    cell = Image.new("RGBA", (CELL, CELL), rgba("water"))
    draw = ImageDraw.Draw(cell)
    for x, y, length in ((3, 5, 9), (19, 11, 8), (8, 20, 10), (22, 27, 7)):
        draw.line((x, y, x + length, y), fill=rgba("water_light"))
        draw.line((x + 2, y + 1, x + length - 3, y + 1), fill=rgba("water_light"))
    return cell


def bush():
    random.seed(5)
    cell = Image.new("RGBA", (CELL, CELL), (0, 0, 0, 0))
    draw = ImageDraw.Draw(cell)
    balls = ((8, 25, 6), (24, 25, 6), (16, 22, 9), (11, 19, 6), (21, 18, 6))
    for x, y, r in balls:
        draw.ellipse((x - r, y - r, x + r, min(y + r, 30)), fill=rgba("leaf_dark"))
    for x, y, r in balls:
        draw.ellipse((x - r + 1, y - r, x + r - 3, y + r - 5), fill=rgba("tuft"))
    for x, y, r in balls:
        draw.ellipse((x - r + 3, y - r + 1, x, y - 2), fill=rgba("grass"))
    for _ in range(7):
        x, y = random.randrange(6, 26), random.randrange(14, 27)
        draw.rectangle((x, y, x + 1, y + 1), fill=rgba("pink"))
    return outlined(cell)


def crate():
    cell = Image.new("RGBA", (CELL, CELL), rgba("brown"))
    draw = ImageDraw.Draw(cell)
    for x in range(4, 28, 6):
        draw.line((x, 4, x, 27), fill=rgba("purple"))
        draw.line((x + 1, 4, x + 1, 27), fill=rgba("gold_dark"))
    for i in range(24):  # the slanted board
        draw.line((i + 2, 28 - i, i + 6, 28 - i), fill=rgba("gold_dark"))
        draw.point((i + 1, 28 - i), fill=rgba("sand_dark"))
        draw.point((i + 7, 28 - i), fill=rgba("purple"))
    for box in ((0, 0, 31, 4), (0, 27, 31, 31), (0, 0, 4, 31), (27, 0, 31, 31)):
        draw.rectangle(box, fill=rgba("gold_dark"), outline=rgba("purple"))
        draw.line((box[0] + 1, box[1] + 1, box[2] - 1, box[1] + 1), fill=rgba("sand_dark"))
    for x in (2, 29):
        for y in (3, 29):
            draw.point((x, y), fill=rgba("silver"))
    return cell


def block():
    cell = Image.new("RGBA", (CELL, CELL), rgba("stone"))
    draw = ImageDraw.Draw(cell)
    speckle(draw, (0, 0, 31, 31), "stone_dark", 40)
    draw.rectangle((0, 0, 31, 31), outline=rgba("gap"))
    draw.line((1, 1, 30, 1), fill=rgba("stone_light"))
    draw.rectangle((5, 5, 26, 26), outline=rgba("gold_dark"))
    draw.rectangle((7, 7, 24, 24), outline=rgba("stone_dark"))
    inlay = cat_design.Coat("gap", "gold", "gold_dark", "gold_light", "gold_dark", "blue", "white")
    rows = cat_design.BRIGHT_SPRITE
    for y, row in enumerate(rows):
        for x, letter in enumerate(row):
            if letter != ".":
                draw.point((8 + x, 8 + y), fill=rgba(getattr(inlay, cat_design.SPRITE_LETTERS[letter])))
    return cell


def fire(frame):
    """An iron bowl on a stand, with one of three frames of its flames."""
    cell = Image.new("RGBA", (CELL, CELL), (0, 0, 0, 0))
    draw = ImageDraw.Draw(cell)
    lean = (-1, 1, 0)[frame]
    for reach, wide, color in ((15, 7, "red"), (12, 5.5, "orange"), (8, 3.8, "yellow"), (4, 2, "white")):
        reach += (0, -1, 2)[frame]
        for i in range(reach):
            t = i / reach
            half = wide * (1 - t) ** 0.7 * (1 + 0.25 * math.sin(t * 7 + frame * 2))
            x = 15.5 + lean * 3 * t * t + math.sin(t * 5 + frame * 2.1) * t
            draw.line((x - half, 17 - i, x + half, 17 - i), fill=rgba(color))
    for x, y in (((9, 6), (21, 3)), ((22, 7), (12, 2)), ((8, 9), (20, 6)))[frame]:
        draw.point((x, y), fill=rgba("orange"))
    draw.polygon(((7, 17), (24, 17), (20, 22), (11, 22)), fill=rgba("gray"))
    draw.line((6, 17, 25, 17), fill=rgba("silver"))
    draw.line((9, 19, 14, 19), fill=rgba("indigo"))
    draw.rectangle((14, 22, 17, 29), fill=rgba("gray"))
    draw.line((14, 22, 14, 29), fill=rgba("indigo"))
    draw.line((9, 31, 22, 31), fill=rgba("gray"))
    draw.line((11, 30, 20, 30), fill=rgba("indigo"))
    return outlined(cell)


def sprites():
    cells = []
    for body, body_dark in (("red", "red_dark"), ("blue", "blue_dark"), ("yellow", "orange"), ("lime", "green")):
        cells += [kart(body, body_dark, math.pi * i / 8) for i in range(9)]
    cells += [puff(), water(), bush(), crate(), block()] + [fire(frame) for frame in range(3)]
    sheet = Image.new("RGBA", (CELL * 8, CELL * 6), (0, 0, 0, 0))
    for i, cell in enumerate(cells):
        sheet.paste(cell, (i % 8 * CELL, i // 8 * CELL))
    save(sheet, "sprites.png")


# --------------------------------------------------------------------- the room

def speckle(draw, box, color, count):
    for _ in range(count if box[3] >= box[1] else 0):
        x, y = random.randint(box[0], box[2]), random.randint(box[1], box[3])
        draw.point((x, y), fill=rgba(color))


def stone(image, box, face="stone", light="stone_light", dark="stone_dark"):
    """One cut stone, lit from above. It goes on at the other side of the picture."""
    left, top, right, bottom = box
    tile = Image.new("RGBA", (right - left + 1, bottom - top + 1), rgba(face))
    draw = ImageDraw.Draw(tile)
    w, h = tile.width - 1, tile.height - 1
    speckle(draw, (1, 2, w - 1, h - 2), dark, w * h // 22)
    speckle(draw, (1, 2, w - 1, h - 2), light, w * h // 40)
    draw.line((0, h, w, h), fill=rgba(dark))
    draw.line((w, 0, w, h), fill=rgba(dark))
    draw.line((0, 0, w, 0), fill=rgba(light))
    draw.line((0, 0, 0, h - 1), fill=rgba(light))
    for corner in ((0, 0), (w, 0), (0, h), (w, h)):
        draw.point(corner, fill=rgba("gap"))
    for shift in (0, -image.width):
        image.paste(tile, (left + shift, top))


def wall():
    """8 by 8 units: a ledge at the top, five rows of stones, and a darker foot."""
    random.seed(11)
    image = Image.new("RGBA", (64, 64), rgba("gap"))
    stone(image, (0, 0, 30, 5), "stone_light", "slab_light", "stone")
    stone(image, (32, 0, 62, 5), "stone_light", "slab_light", "stone")
    for row, joints in enumerate(((0, 25, 43), (12, 33, 54), (2, 20, 44), (10, 36, 52), (4, 27, 47))):
        top = 8 + row * 9
        for joint, following in zip(joints, joints[1:] + (joints[0] + 64,)):
            face = random.choice(("stone", "stone", "stone", "slab"))
            stone(image, (joint, top, following - 2, top + 7), face)
    for x in (0, 32):
        stone(image, (x, 54, x + 30, 63), "stone_dark", "stone", "gap")
    return image


def wall_moss():
    random.seed(4)
    image = wall()
    draw = ImageDraw.Draw(image)
    for x in range(64):
        hang = 5 + 7 * math.sin(x / 64 * 2 * math.pi + 1) + 4 * math.sin(x / 64 * 6 * math.pi) + random.random() * 5
        for y in range(6, 6 + max(0, round(hang))):
            draw.point((x, y), fill=rgba("moss" if random.random() < 0.55 else "moss_dark"))
        rise = 3 + 4 * math.sin(x / 64 * 2 * math.pi + 4) + random.random() * 4
        for y in range(64 - max(0, round(rise)), 64):
            draw.point((x, y), fill=rgba("moss" if random.random() < 0.4 else "moss_dark"))
    return image


def wall_cat():
    """A relief of a cat with two tails, the engine's own spirit."""
    image = wall()
    draw = ImageDraw.Draw(image)
    draw.rectangle((13, 10, 50, 51), fill=rgba("gap"))
    draw.rectangle((14, 11, 49, 50), fill=rgba("stone_dark"), outline=rgba("stone_light"))
    draw.line((15, 49, 48, 49), fill=rgba("stone"))
    # The cat in stone: only the shapes that still read from across the room.
    def carve(points, color, shift=0):
        draw.polygon([(15.9 + x * 1.95 + shift, 16.4 + y * 1.95 + shift) for x, y, *_ in points], fill=rgba(color))

    tails = [cat_design.ribbon(tail, cat_design.TAIL_WIDTHS) for tail in cat_design.TAILS]
    flames = [cat_design.flame(*cat_design.flame_place(tail)) for tail in cat_design.TAILS]
    for shape, color in [(tail, "stone_light") for tail in tails] + [(flame, "slab_light") for flame in flames] + [
        (cat_design.BODY, "stone_light"), (cat_design.HEAD, "stone_light")
    ]:
        carve(shape, "gap", 1)
        carve(shape, color)
    for ear in cat_design.EARS:
        carve(ear, "stone_dark")
    for x in (26, 34):
        draw.rectangle((x, 27, x + 3, 30), fill=rgba("gap"))
        draw.point((x + 1, 28), fill=rgba("slab_light"))
    draw.line((31, 32, 32, 32), fill=rgba("gap"))
    draw.line((30, 34, 33, 34), fill=rgba("gap"))
    draw.line((31, 41, 31, 46), fill=rgba("stone_dark"))
    return image


def slabs():
    random.seed(8)
    image = Image.new("RGBA", (64, 64), rgba("gap"))
    for x, y, w, h in ((0, 0, 31, 31), (32, 0, 31, 15), (32, 16, 31, 15), (0, 32, 15, 31), (16, 32, 15, 31), (32, 32, 31, 31)):
        stone(image, (x, y, x + w - 1, y + h - 1), random.choice(("slab", "slab", "stone")), "slab_light", "stone_dark")
    draw = ImageDraw.Draw(image)
    draw.line((36, 38, 42, 43, 41, 48, 47, 54), fill=rgba("gap"))
    draw.line((8, 5, 11, 12, 18, 14), fill=rgba("gap"))
    return image


def pillar():
    random.seed(2)
    image = Image.new("RGBA", (24, 64), rgba("stone"))
    draw = ImageDraw.Draw(image)
    for x, color in ((3, "stone_dark"), (4, "stone_light"), (9, "stone_dark"), (10, "stone_light"), (15, "stone_dark"), (16, "stone_light"), (21, "stone_dark")):
        draw.line((x, 9, x, 54), fill=rgba(color))
    for y in (24, 40):
        draw.line((0, y, 23, y), fill=rgba("gap"))
    speckle(draw, (0, 9, 23, 54), "stone_dark", 40)
    for top, bottom in ((0, 4), (5, 8), (55, 58), (59, 63)):
        stone(image, (0, top, 23, bottom), "stone_light", "slab_light", "stone_dark")
    return image


def gate():
    image = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    for x in range(5, 64, 10):
        draw.rectangle((x, 0, x + 3, 60), fill=rgba("gray"))
        draw.line((x + 1, 0, x + 1, 60), fill=rgba("silver"))
        draw.line((x + 3, 0, x + 3, 60), fill=rgba("black"))
        draw.polygon(((x, 60), (x + 3, 60), (x + 1.5, 63)), fill=rgba("silver"))
    for y in (8, 30, 52):
        draw.rectangle((0, y, 63, y + 3), fill=rgba("gray"))
        draw.line((0, y, 63, y), fill=rgba("silver"))
        draw.line((0, y + 3, 63, y + 3), fill=rgba("black"))
        for x in range(6, 64, 10):
            draw.rectangle((x, y + 1, x + 1, y + 2), fill=rgba("gold"))
    return image


def statue():
    """The golden cat as a mesh for Poly3D.draw, 16 units high, with its feet at y = 0."""
    gold = cat_design.Coat("night", "gold", "gold_dark", "gold_light", "gold_dark", "blue", "white")
    slots = {name: i + 1 for i, name in enumerate(COLORS)}
    points, faces = {}, []
    for *corners, color in cat_design.mesh(gold):
        # There y goes down and z towards the viewer. Here it's up and away.
        corners = [(x - 8, 15.8 - y, -z) for x, y, z in corners]
        if color == "gold":
            a, b, c = corners
            normal = cat_design.unit(cat_design.cross(cat_design.sub(b, a), cat_design.sub(c, a)))
            light = cat_design.dot(normal, cat_design.unit((-0.5, 0.7, -0.5)))
            color = "gold_light" if light > 0.93 else "gold" if light > 0.25 else "orange" if light > -0.25 else "gold_dark"
        corners = [tuple(round(k, 3) + 0 for k in corner) for corner in corners]
        if len(set(corners)) < 3:
            continue
        numbers = [points.setdefault(corner, len(points) + 1) for corner in corners]
        faces.append("{ %d, %d, %d, color = %d }" % (*numbers, slots[color]))

    def rows(items, count):
        return "\n".join("    " + ", ".join(items[i:i + count]) + "," for i in range(0, len(items), count))

    path = LIBRARY / "models/cat.lua"
    path.parent.mkdir(exist_ok=True)
    path.write_text(f"""\
-- The golden cat, {len(faces)} triangles. Made by scripts/gen_poly3d_art.py from the
-- engine's own cat, so change it there. The colors are places in palette.png.
---@type Poly3D.Mesh
return {{
  points = {{
{rows(["{ %g, %g, %g }" % point for point in points], 5)}
  }},
  faces = {{
{rows(faces, 3)}
  }},
}}
""")
    print("models/cat.lua", path.stat().st_size, "bytes")


def room():
    for make in (wall, wall_moss, wall_cat, slabs, pillar, gate):
        save(make(), f"images/{make.__name__}.png")
    statue()


# --------------------------------------------------------------------- pictures

def palm():
    image = Image.new("RGBA", (48, 64), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    for i in range(44):
        x = 20 + round(5 * math.sin(i / 44 * 1.6))
        draw.line((x, 62 - i, x + 5 - i // 18, 62 - i), fill=rgba("brown" if i % 5 else "purple"))
        draw.point((x + 1, 62 - i), fill=rgba("sand_dark" if i % 5 else "brown"))
    top_x, top_y = 27, 18
    for angle, reach, color in ((200, 21, "leaf_dark"), (-20, 20, "leaf_dark"), (235, 15, "leaf_dark"), (-60, 14, "leaf_dark"),
                                (175, 21, "tuft"), (5, 19, "tuft"), (215, 20, "grass"), (-38, 19, "grass"), (270, 12, "tuft")):
        a = math.radians(angle)
        for step in range(reach * 2):
            t = step / 2
            x = top_x + math.cos(a) * t
            y = top_y + math.sin(a) * t * 0.7 + (t / reach) ** 2 * 13
            width = 3.2 * math.sin(min(1, t / reach + 0.12) * math.pi) + 0.8
            draw.line((x, y - width / 2, x, y + width), fill=rgba(color))
    for x, y in ((25, 20), (29, 21), (27, 23)):
        draw.ellipse((x - 1, y - 1, x + 2, y + 2), fill=rgba("brown"))
    save(outlined(image), "images/palm.png")


def hills():
    width, height = 320, 56
    image = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    turn = 2 * math.pi / width
    for x, y, size in ((40, 14, 10), (150, 8, 7), (235, 17, 12)):
        for dx, dy, r in ((-1.5, 0.3, 0.6), (-0.6, -0.1, 0.9), (0.5, 0, 0.8), (1.4, 0.35, 0.55)):
            cx, cy, r = x + dx * size, y + dy * size, r * size
            draw.ellipse((cx - r, cy - r * 0.7, cx + r, cy + r * 0.7), fill=rgba("white"))
        draw.rectangle((x - size * 2.2, y + size * 0.45, x + size * 2.2, y + size), fill=(0, 0, 0, 0))
    for color, base, waves in (("far_hill", 20, ((3, 0.5, 6), (5, 2, 4), (11, 1, 2))), ("near_hill", 9, ((2, 2, 4), (7, 0, 3), (13, 1, 1)))):
        for x in range(width):
            top = base + sum(high * math.sin(times * x * turn + shift) for times, shift, high in waves)
            draw.line((x, height - round(max(top, 0)), x, height), fill=rgba(color))
    save(image, "images/hills.png")


if __name__ == "__main__":
    palette()
    track()
    sprites()
    palm()
    hills()
    room()

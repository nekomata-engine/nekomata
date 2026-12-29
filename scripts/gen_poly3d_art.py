# Regenerates the art of the poly3d library's race: python3 scripts/gen_poly3d_art.py
"""The race track's map, the karts and the rest of the poly3d demo's art.

Requires Pillow (`pip install pillow`). Reads the track's points from
site/community/libraries/poly3d/scenes/track.lua, so the road is drawn where
the game drives. Writes, in the same library's folder:

- palette.png         Pico-8's 16 colors, then 16 more for the race
- sprites.png         32x32 cells, 8 in a row: 4 karts seen from 9 sides each
                      (from behind, then turning right until from the front),
                      a puff of dust, a tile of water, a bush
- images/track.png    the island from above, 4 pixels per unit
- images/hills.png    the horizon, which repeats sideways
- images/palm.png

Run from anywhere. Running it again changes nothing.
"""

import math
import random
import re
from pathlib import Path

from PIL import Image, ImageDraw

LIBRARY = Path(__file__).resolve().parent.parent / "site/community/libraries/poly3d"

PICO8 = """000000 1d2b53 7e2553 008751 ab5236 5f574f c2c3c7 fff1e8
           ff004d ffa300 ffec27 00e436 29adff 83769c ff77a8 ffccaa""".split()
RACE = {
    "grass": "5cc04e", "grass_dark": "4fb14a", "tuft": "3a9a47", "sand": "f7dca0",
    "sand_dark": "e3bd7c", "water": "2b8fe0", "water_light": "5fb8f5", "road": "77727f",
    "road_dark": "6b6673", "haze": "cdeaff", "far_hill": "8fbce8", "near_hill": "5f97c9",
    "leaf_dark": "1f7a44", "red_dark": "b3123f", "blue_dark": "1660b8", "foam": "a8dcff",
}
NAMES = "black navy purple green brown gray silver white red orange yellow lime blue indigo pink peach".split()
COLORS = dict(zip(NAMES, PICO8)) | RACE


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
    image = Image.new("RGB", (16, 2))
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


def sprites():
    cells = []
    for body, body_dark in (("red", "red_dark"), ("blue", "blue_dark"), ("yellow", "orange"), ("lime", "green")):
        cells += [kart(body, body_dark, math.pi * i / 8) for i in range(9)]
    cells += [puff(), water(), bush()]
    sheet = Image.new("RGBA", (CELL * 8, CELL * 5), (0, 0, 0, 0))
    for i, cell in enumerate(cells):
        sheet.paste(cell, (i % 8 * CELL, i // 8 * CELL))
    save(sheet, "sprites.png")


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

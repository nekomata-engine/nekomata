"""The nekomata cat: one set of points and colours for every picture of it.

This is the only place that says what the cat looks like. docs/cat/README.md
has the drawing rules in words. `scripts/gen_cat_art.py` makes the files from
this one (`just cat-art`), and other scripts can import it for their own.

Everything sits on the sprite's grid: 16 units wide and 16 high, x to the
right, y down, z towards the viewer. The cat faces the viewer, with its middle
at x = 8. A point is (x, y), or (x, y, SHARP) for a corner that stays a corner.

- `svg(coat)` curves through the points, `svg(coat, "polygons")` joins them
  with straight lines, and `svg(coat, "silhouette")` fills them with one color.
- `mesh(coat)` is a 3D model. The face, the markings and the tails are the same
  points, painted on a body with the same proportions.
- `SPRITES` are drawn by hand: at 16 pixels every pixel is a decision.

Only the standard library is used here.
"""

import math
from dataclasses import dataclass, replace

SHARP = 1
MIDDLE = 8


@dataclass(frozen=True)
class Coat:
    """The colours of a cat, as "#rrggbb": five different ones each."""

    line: str  # outline, pupils and mouth
    coat: str
    mark: str  # stripes and the inside of the ears
    light: str  # muzzle, chest and paws
    nose: str
    flame: str  # the flames, and the eyes
    core: str  # the middle of a flame, and the glint in the eyes


# Where the picture can choose: ginger on dark, dark blue on light.
GINGER = Coat("#1d2b53", "#ffb45e", "#d9682b", "#fff1e8", "#d9682b", "#29adff", "#fff1e8")
DARK_BLUE = Coat("#141a33", "#33407a", "#83769c", "#83769c", "#141a33", "#29adff", "#fff1e8")

# The same two in the Pico-8 palette that games start with, for a picture that
# a game draws by palette slot (`gfx.tri_batch`) or that palette edits recolor.
GINGER_PICO8 = Coat("#1d2b53", "#ffa300", "#ab5236", "#fff1e8", "#ab5236", "#29adff", "#fff1e8")
DARK_BLUE_PICO8 = Coat("#000000", "#1d2b53", "#83769c", "#83769c", "#000000", "#29adff", "#fff1e8")


def with_flame(coat, flame):
    """`coat` with flames and eyes of another colour. Only games do this."""
    return replace(coat, flame=flame)


# --- the points ---------------------------------------------------------


def mirrored(points):
    return [(2 * MIDDLE - x, y, *rest) for x, y, *rest in reversed(points)]


def both(points):
    return [points, mirrored(points)]


def whole(half):
    """Closes an outline from its right half, from the top to the bottom."""
    return [*half, *mirrored(half)]


HEAD = whole(
    [(9.7, 3.85, SHARP), (11.75, 1.3, SHARP), (11.95, 4.7), (12.45, 7.4, SHARP), (10.9, 9.3), (9.1, 10.25)]
)
EARS = both([(4.5, 2.6, SHARP), (4.65, 4.6, SHARP), (6.1, 4.3, SHARP)])
STRIPES = [
    [(7.62, 4.15, SHARP), (8.38, 4.15, SHARP), (8, 5.85, SHARP)],
    *both([(6.45, 4.15, SHARP), (7.25, 4.15, SHARP), (7, 5.45, SHARP)]),
]
CHEEKS = both([(4.25, 7, SHARP), (5.3, 7.6, SHARP), (4.4, 7.85, SHARP)])
MUZZLE = whole([(8, 7.05), (9.1, 7.7), (9.75, 8.6), (9.15, 9.45), (8, 9.8)])
EYE_RIMS = both(
    [(4.85, 6.15, SHARP), (5.4, 5.55), (6.2, 5.4), (6.95, 5.85), (7.2, 6.6), (6.8, 7.25), (6, 7.5), (5.25, 7.1)]
)
EYES = both([(5.2, 6.25), (5.6, 5.85), (6.2, 5.75), (6.7, 6.08), (6.88, 6.6), (6.6, 7.05), (6, 7.2), (5.45, 6.9)])
PUPILS = both([(6.1, 5.85), (6.45, 6.2), (6.48, 6.7), (6.1, 7.1), (5.72, 6.7), (5.75, 6.2)])
# Not mirrored: the light comes from the left.
GLINTS = [[(x, 5.95), (x + 0.42, 6.15), (x + 0.3, 6.5), (x - 0.05, 6.4)] for x in (5.88, 9.68)]
NOSE = [(7.4, 7.85, SHARP), (8.6, 7.85, SHARP), (8, 8.5, SHARP)]
MOUTH = both(
    [(8, 8.4, SHARP), (8.12, 8.85, SHARP), (8.62, 9.02), (9.12, 8.6, SHARP), (9.25, 8.72, SHARP), (8.7, 9.3), (8, 9.08, SHARP)]
)

BODY = whole([(9.8, 9.4), (10.6, 11.6), (12.1, 13.6), (11.5, 15.8, SHARP)])
CHEST = [(6.8, 9.8), (9.2, 9.8), (9.4, 11.3), (8, 13.2, SHARP), (6.6, 11.3)]
PAWS = both([(5.1, 15.7, SHARP), (5.2, 14.9), (6.3, 14.5), (7.6, 14.9), (7.7, 15.7, SHARP)])
BETWEEN_LEGS = [(7.83, 13.4, SHARP), (8.07, 13.4, SHARP), (8.17, 15.7, SHARP), (7.93, 15.7, SHARP)]

# Middle lines with z, and how thick each point is. Both tails start together,
# low on the back and just above the floor.
TAIL = [(7.7, 13.7, -4.2), (4.6, 14.2, -4.6), (1.8, 13.9, -4), (0.55, 11.7, -3.4), (2.2, 8.6, -3), (1.4, 4.6, -2.6)]
TAIL_WIDTHS = [0.6, 0.7, 0.8, 0.75, 0.58, 0.4]
TAILS = [TAIL, [(2 * MIDDLE - x, y, z) for x, y, z in TAIL]]


def flame(x, y):
    """A flame whose widest part is at (x, y)."""
    return [
        (x, y - 4.2, SHARP),
        (x + 0.55, y - 2.4),
        (x + 1.35, y - 1),
        (x + 1, y + 0.35),
        (x, y + 0.75),
        (x - 1, y + 0.35),
        (x - 1.35, y - 1),
        (x - 0.35, y - 2),
    ]


def flame_core(x, y):
    return [(x + (px - x) * 0.45, y + (py - y) * 0.5 + 0.15, *rest) for px, py, *rest in flame(x, y)]


def flame_place(tail):
    x, y, _ = tail[-1]
    return x, y - 0.2


def ribbon(line, widths):
    """The outline around a middle line."""
    left, right = [], []
    for i, (point, width) in enumerate(zip(line, widths)):
        before, after = line[max(0, i - 1)], line[min(len(line) - 1, i + 1)]
        dx, dy = after[0] - before[0], after[1] - before[1]
        length = math.hypot(dx, dy)
        dx, dy = dx / length * width, dy / length * width
        sharp = [SHARP] if i in (0, len(line) - 1) else []
        left.append((point[0] - dy, point[1] + dx, *sharp))
        right.append((point[0] + dy, point[1] - dx, *sharp))
    return left + right[::-1]


# --- flat drawings ------------------------------------------------------


def layers(coat):
    """What to draw, from back to front: (colour, points, whether it has an outline)."""
    out = [(coat.coat, ribbon(tail, TAIL_WIDTHS), True) for tail in TAILS]
    for tail in TAILS:
        out += [(coat.flame, flame(*flame_place(tail)), True), (coat.core, flame_core(*flame_place(tail)), False)]
    out += [(coat.coat, BODY, True), (coat.light, CHEST, False)]
    out += [(coat.light, paw, False) for paw in PAWS]
    out += [(coat.line, BETWEEN_LEGS, False), (coat.coat, HEAD, True)]
    out += [(colour, shape, False) for colour, shape in [*face_marks(coat), (coat.light, MUZZLE), *face_details(coat)]]
    return out


def face_marks(coat):
    return [(coat.mark, shape) for shape in [*EARS, *CHEEKS, *STRIPES]]


def face_details(coat):
    out = []
    for colour, shapes in [
        (coat.line, EYE_RIMS),
        (coat.flame, EYES),
        (coat.line, PUPILS),
        (coat.core, GLINTS),
        (coat.nose, [NOSE]),
        (coat.line, MOUTH),
    ]:
        out += [(colour, shape) for shape in shapes]
    return out


def is_sharp(point):
    return len(point) > 2


def number(value):
    return f"{round(value, 2) + 0:g}"  # + 0 turns -0 into 0


def path(points, curved):
    if not curved:
        return "M" + "L".join(f"{number(x)} {number(y)}" for x, y, *_ in points) + "Z"
    n = len(points)
    out = f"M{number(points[0][0])} {number(points[0][1])}"
    for i in range(n):
        a, b, c, d = (points[(i + k) % n] for k in (-1, 0, 1, 2))
        # At a sharp corner the curve heads straight for the next point.
        first = [b[k] + ((c[k] - b[k]) * 0.25 if is_sharp(b) else (c[k] - a[k]) * 0.17) for k in (0, 1)]
        second = [c[k] - ((c[k] - b[k]) * 0.25 if is_sharp(c) else (d[k] - b[k]) * 0.17) for k in (0, 1)]
        out += "C" + " ".join(number(v) for v in (*first, *second, c[0], c[1]))
    return out + "Z"


def svg(coat, style="curves"):
    """The cat as an SVG file: "curves", "polygons" (no outline) or "silhouette"."""
    shapes = []
    for colour, points, has_outline in layers(coat):
        if style == "silhouette":
            if has_outline:
                shapes.append(f'<path d="{path(points, True)}"/>')
            continue
        line = ""
        if has_outline and style == "curves":
            line = f' stroke="{coat.line}" stroke-width=".7" stroke-linejoin="round" paint-order="stroke"'
        shapes.append(f'<path fill="{colour}"{line} d="{path(points, style == "curves")}"/>')
    body = "\n".join(shapes)
    fill = ' fill="currentColor"' if style == "silhouette" else ""
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1.2 18 18"'
        f"{fill}>\n<title>The nekomata cat</title>\n{body}\n</svg>\n"
    )


# --- the 3D model -------------------------------------------------------

SIDES = 8

# Rings around the head and the body: (y, half width, half depth, z).
HEAD_RINGS = [(10.2, 0.9, 0.9, 0.5), (9.2, 2.8, 2.3, 0.2), (7.5, 4.2, 3.1, 0), (5.3, 3.85, 3, 0), (3.9, 2.6, 2.2, -0.2)]
BODY_RINGS = [(9.6, 1.7, 1.6, -0.4), (11.6, 2.6, 2.1, -0.8), (13.6, 3.8, 3.1, -1.4), (15.1, 4.2, 3.5, -1.5), (15.8, 4, 3.3, -1.5)]
# The muzzle comes out of the head: (z, half width, half height).
MUZZLE_RINGS = [(0, 1.75, 1.3), (3.3, 1.55, 1.1), (3.95, 1, 0.7)]
MUZZLE_Y = 8.65
LEGS = [[(8 + s * 1.3, 11.5, 0.9), (8 + s * 1.6, 13.6, 1.6), (8 + s * 1.6, 15.8, 1.8)] for s in (-1, 1)]
LEG_WIDTHS = [0.95, 1, 1.1]
FLAME_RINGS = [(0.6, 0.5), (0, 1.15), (-1.2, 1.2), (-2.4, 0.6), (-4, 0.05)]


def angles(sides):
    return [(k + 0.5) / sides * math.tau for k in range(sides)]


def ring_around_y(x, y, z, width, depth, sides=SIDES):
    return [(x + width * math.cos(a), y, z + depth * math.sin(a)) for a in angles(sides)]


def sub(a, b):
    return tuple(p - q for p, q in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def unit(a):
    length = math.sqrt(dot(a, a))
    return tuple(p / length for p in a)


def skin(rings, colour_of):
    """Triangles over a row of rings, closed at both ends, facing outwards."""
    middle_of = lambda ring: tuple(sum(p[k] for p in ring) / len(ring) for k in range(3))
    out = []

    def add(a, b, c, colour, away_from):
        normal = cross(sub(b, a), sub(c, a))
        if dot(normal, normal) < 1e-9:
            return
        if dot(normal, sub(middle_of([a, b, c]), away_from)) < 0:
            b, c = c, b
        out.append((a, b, c, colour))

    for i, (ring, following) in enumerate(zip(rings, rings[1:])):
        centre = middle_of([middle_of(ring), middle_of(following)])
        for k in range(len(ring)):
            m = (k + 1) % len(ring)
            add(ring[k], following[k], following[m], colour_of(i), centre)
            add(ring[k], following[m], ring[m], colour_of(i), centre)
    for ring, neighbour, i in ((rings[0], rings[1], 0), (rings[-1], rings[-2], len(rings) - 2)):
        for k in range(1, len(ring) - 1):
            add(ring[0], ring[k], ring[k + 1], colour_of(i), middle_of(neighbour))
    return out


def tube(line, widths, colour_of, sides=6):
    rings = []
    for i, (point, width) in enumerate(zip(line, widths)):
        along = unit(sub(line[min(len(line) - 1, i + 1)], line[max(0, i - 1)]))
        u = unit((-along[1], along[0], 0))
        v = cross(along, u)
        rings.append(
            [tuple(p + width * (u[k] * math.cos(a) + v[k] * math.sin(a)) for k, p in enumerate(point)) for a in angles(sides)]
        )
    return skin(rings, colour_of)


def area(points):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def cut_to_triangles(points):
    """Splits a flat outline into triangles by cutting off its corners."""
    left = [(x, y) for x, y, *_ in points]
    if area(left) < 0:
        left.reverse()
    out = []
    while len(left) > 3:
        for i in range(len(left)):
            a, b, c = left[i - 1], left[i], left[(i + 1) % len(left)]
            inside = lambda p: all(area([s, t, p]) >= 0 for s, t in ((a, b), (b, c), (c, a)))
            if area([a, b, c]) > 1e-9 and not any(inside(p) for p in left if p not in (a, b, c)):
                out.append([a, b, c])
                del left[i]
                break
        else:
            raise ValueError(f"can't cut {points}")
    return [*out, left]


def split(shape, a, b):
    """Cuts a flat shape along the line through a and b: (the left part, the right part)."""
    left, right = [], []
    for p, q in zip(shape, shape[1:] + shape[:1]):
        here, there = area([a, b, p]), area([a, b, q])
        if here >= 0:
            left.append(p)
        if here <= 0:
            right.append(p)
        if (here > 0 > there) or (here < 0 < there):
            t = here / (here - there)
            middle = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)
            left.append(middle)
            right.append(middle)
    return [part if len(part) > 2 and abs(area(part)) > 1e-6 else [] for part in (left, right)]


def is_convex(points):
    turns = [area([a, b, c]) for a, b, c in zip(points, points[1:] + points[:1], points[2:] + points[:2])]
    return all(t >= 0 for t in turns)


def painted(surface, paint):
    """A surface with flat shapes painted on its front: `paint` is (colour, points), the last on top.

    The shapes are cut out of the surface's own triangles, so they lie exactly
    in it: from the side, nothing stands off, and nothing can flicker.
    """
    stamps = []
    for colour, points in paint:
        flat = [(x, y) for x, y, *_ in points]
        if area(flat) < 0:
            flat.reverse()
        stamps += [(colour, piece) for piece in ([flat] if is_convex(flat) else cut_to_triangles(flat))]

    out = []
    for a, b, c, base in surface:
        normal = cross(sub(b, a), sub(c, a))
        if normal[2] < 1e-6:  # it faces away, or is seen from its side
            out.append((a, b, c, base))
            continue
        pieces = [(base, [a[:2], b[:2], c[:2]])]
        for colour, stamp in stamps:
            following = []
            for old, piece in pieces:
                rest, outside = piece, []
                for p, q in zip(stamp, stamp[1:] + stamp[:1]):
                    rest, cut_off = split(rest, p, q)
                    if cut_off:
                        outside.append((old, cut_off))
                    if not rest:
                        break
                following += [*outside, (colour, rest)] if rest else [(old, piece)]
            pieces = following
        if len(pieces) == 1 and pieces[0][0] == base:
            out.append((a, b, c, base))
            continue
        for colour, piece in pieces:
            corners = [(x, y, a[2] - (normal[0] * (x - a[0]) + normal[1] * (y - a[1])) / normal[2]) for x, y in piece]
            for k in range(1, len(corners) - 1):
                if area([corners[0][:2], corners[k][:2], corners[k + 1][:2]]) > 1e-6:
                    out.append((corners[0], corners[k], corners[k + 1], colour))
    return out


def mesh(coat):
    """The 3D model: triangles (a, b, c, colour), each corner (x, y, z).

    Seen from outside, `cross(b - a, c - a)` points at the viewer. As y goes
    down here, that is clockwise on screen. The feet stand at y = 15.8.
    """
    plain = lambda colour: lambda _: colour
    out = []
    for tail in TAILS:
        out += tube(tail, TAIL_WIDTHS, plain(coat.coat))
        x, y, z = tail[-1]
        fire = skin([ring_around_y(x, y + dy, z, r, r, 5) for dy, r in FLAME_RINGS], plain(coat.flame))
        out += painted(fire, [(coat.core, flame_core(x, y))])

    round_y = lambda rings: [ring_around_y(MIDDLE, y, z, w * 1.06, d * 1.06) for y, w, d, z in rings]
    body = skin(round_y(BODY_RINGS), plain(coat.coat))
    out += painted(body, [(coat.light, CHEST)])
    for leg in LEGS:
        out += tube(leg, LEG_WIDTHS, lambda i: coat.light if i == 1 else coat.coat)

    head = skin(round_y(HEAD_RINGS), plain(coat.coat))
    muzzle = skin(
        [[(MIDDLE + w * math.cos(a), MUZZLE_Y + h * math.sin(a), z) for a in angles(SIDES)] for z, w, h in MUZZLE_RINGS],
        plain(coat.light),
    )
    eyes = [paint for paint in face_details(coat) if paint[1] is not NOSE and paint[1] not in MOUTH]
    out += painted(head, [*[(coat.mark, shape) for shape in [*CHEEKS, *STRIPES]], *eyes])
    out += painted(muzzle, [(coat.nose, NOSE), *[(coat.line, shape) for shape in MOUTH]])
    for side in (-1, 1):
        out += ear(side, coat)
    return out


def ear(side, coat):
    at = lambda x, y, z: (MIDDLE + side * x, y, z)
    outer, inner, back, tip = at(3.9, 5, 0.6), at(1.3, 4, 0.9), at(2.7, 4.4, -1.5), at(3.75, 1.2, -0.3)
    middle = tuple(sum(p) / 4 for p in zip(outer, inner, back, tip))
    out = []
    for a, b, c in ((outer, inner, tip), (inner, back, tip), (back, outer, tip)):
        if dot(cross(sub(b, a), sub(c, a)), sub(a, middle)) < 0:
            b, c = c, b
        out.append((a, b, c, coat.coat))
    # The inside of the ear is its front, a size smaller.
    x, y = (sum(corner[k] for corner in out[0][:3]) / 3 for k in (0, 1))
    inside = [(x + (px - x) * 0.62, y + (py - y) * 0.62) for px, py, _ in out[0][:3]]
    return painted(out, [(coat.mark, inside)])


# --- the sprite ---------------------------------------------------------

# Letters are the fields of a coat: o line, a coat, m mark, c light, n nose,
# e eyes, f flame, k core.
SPRITE_LETTERS = {"o": "line", "a": "coat", "m": "mark", "c": "light", "n": "nose", "e": "flame", "f": "flame", "k": "core"}

# A bright coat gets its darker stripes along the edge, to stand out on light too.
BRIGHT_SPRITE = [
    ".f............f.",
    "fff.m......m.fff",
    "fkf.mm....mm.fkf",
    ".f..mmm..mmm..f.",
    ".a..maammaam..a.",
    ".am.meoaaoem.ma.",
    "..a.aeoaaoea.a..",
    "..a.maaccaam.a..",
    ".am..mcnncm..ma.",
    ".a....mccm....a.",
    "am...maccam...ma",
    "a....maccam....a",
    "am..maaccaam..ma",
    ".am.maaooaam.ma.",
    "..mamccaaccmam..",
    "....mccmmccm....",
]
DARK_SPRITE = [
    ".f............f.",
    "fff.m......m.fff",
    "fkf.mm....mm.fkf",
    ".f..mmm..mmm..f.",
    ".a..maammaam..a.",
    ".aa.meoaaoem.aa.",
    "..a.aeoaaoea.a..",
    "..a.aaaaaaaa.a..",
    ".aa..acnnca..aa.",
    ".a....aaaa....a.",
    "aa...aaccaa...aa",
    "a....aaccaa....a",
    "aa..aaaaaaaa..aa",
    ".aa.aaaooaaa.aa.",
    "..aaaccaaccaaa..",
    "....accaacca....",
]
# The head alone, for a bigger picture such as a texture. It has room for the
# round eyes and the mouth. For a bright coat on something dark: no outline.
HEAD_SPRITE = [
    "....a......................a....",
    "....aa....................aa....",
    "....ama..................ama....",
    "....amma................amma....",
    "....ammma..............ammma....",
    "....aaaaaaaaaaaaaaaaaaaaaaaa....",
    "....aaaaaaammaammaammaaaaaaa....",
    "....aaaaaaamaaammaaamaaaaaaa....",
    "....aaaoooooaaammaaaoooooaaa....",
    "....aaofkoofoaaaaaaofkoofoaa....",
    "...maaofooofoaaaaaaofooofoaam...",
    "...mmaofooofoaaaaaaofooofoamm...",
    "...aaaoffoffoaaccaaoffoffoaaa...",
    "...mmaaoooooaaccccaaoooooaamm...",
    "...maaaaaaaaaccccccaaaaaaaaam...",
    "...aaaaaaaaaccnnnnccaaaaaaaaa...",
    "...aaaaaaaaacccnncccaaaaaaaaa...",
    "....aaaaaaacoccooccocaaaaaaa....",
    ".....aaaaaaccooccooccaaaaaa.....",
    "......aaaaaaccccccccaaaaaa......",
    "........aaaaaaccccaaaaaa........",
    "..........aaaaaaaaaaaa..........",
]
# Other faces, as rows that replace the sprite's own from FACE_X on.
FACE_X = 4
LOOKS_RIGHT = {5: "meoaaeom", 6: "aeoaaeoa"}
EYES_SHUT = {5: "maaaaaam", 6: "aooaaooa", 9: "..moom.."}


def is_dark(colour):
    r, g, b = (int(colour[i : i + 2], 16) for i in (1, 3, 5))
    return 0.3 * r + 0.6 * g + 0.1 * b < 110


def sprite(coat, face=None):
    """The 16x16 sprite: rows of "#rrggbb", or None where it's see-through."""
    rows = DARK_SPRITE if is_dark(coat.coat) else BRIGHT_SPRITE
    for y, part in (face or {}).items():
        rows = [*rows[:y], rows[y][:FACE_X] + part + rows[y][FACE_X + len(part) :], *rows[y + 1 :]]
    return colored(rows, coat)


def head_sprite(coat):
    """The head, 32 pixels wide, as `sprite` gives it."""
    return colored(HEAD_SPRITE, coat)


def colored(rows, coat):
    return [[None if c == "." else getattr(coat, SPRITE_LETTERS[c]) for c in row] for row in rows]

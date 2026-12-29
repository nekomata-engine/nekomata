# Draws sprites.png: a row of 16x16 cells. Needs Pillow.
from PIL import Image
P = {"k": (0, 0, 0), "w": (255, 241, 232), "g": (95, 87, 79), "l": (194, 195, 199), "b": (171, 82, 54),
     "o": (255, 163, 0), "y": (255, 236, 39), "r": (255, 0, 77), "u": (41, 173, 255), "n": (0, 135, 81), "d": (29, 43, 83)}
im = Image.new("RGBA", (128, 16), (0, 0, 0, 0))
def cell(i, f):
    for y in range(16):
        for x in range(16):
            c = f(x, y)
            if c: im.putpixel((i * 16 + x, y), P[c] + (255,))
def crate(x, y):
    if x in (0, 15) or y in (0, 15): return "k"
    if x in (1, 2, 13, 14) or y in (1, 2, 13, 14): return "o"
    if abs(x - y) < 2: return "o"
    return "b" if (x + y) % 5 else "k"
cell(0, crate)
cell(1, lambda x, y: "g" if y % 4 == 3 or (x + (4 if y // 4 % 2 else 0)) % 8 == 7 else "l")
def floor(x, y):  # An arrow and a corner dot, so a wrong repeat shows.
    if x == 0 or y == 0: return "w"
    if x < 4 and y < 4: return "y"
    if 5 <= y <= 12 and abs(x - 8) <= (y - 5) // 2: return "u"
    return "d"
cell(2, floor)
cell(3, lambda x, y: "b" if x % 8 in (2, 3, 4) or y in (3, 4, 11, 12) else None)
cell(4, lambda x, y: "r" if (x + y) // 4 % 2 else "o")
cell(5, lambda x, y: "u" if (x + y) // 4 % 2 else "d")
cell(6, lambda x, y: "n" if (x // 4 + y // 4) % 2 else "y")
im.save("sprites.png")

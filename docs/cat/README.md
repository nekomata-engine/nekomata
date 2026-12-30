# The nekomata cat

One cat with two coats. Use these files, or draw your own by the rules below.

| | Ginger, on dark | Dark blue, on light |
|---|---|---|
| Vector | <img src="cat-ginger.svg" width="160" alt="Ginger cat with two raised tails, a blue flame on each"> | <img src="cat-dark-blue.svg" width="160" alt="The same cat in dark blue"> |
| Polygons | <img src="cat-ginger-polygons.svg" width="160" alt="Ginger cat in straight-edged shapes, without an outline"> | <img src="cat-dark-blue-polygons.svg" width="160" alt="Dark blue cat in straight-edged shapes, without an outline"> |
| Sprite, 16×16 | [cat-ginger.png](cat-ginger.png) | [cat-dark-blue.png](cat-dark-blue.png) |
| 3D model | [cat-ginger.obj](cat-ginger.obj) | [cat-dark-blue.obj](cat-dark-blue.obj) |

For one flat color there is [cat-silhouette.svg](cat-silhouette.svg).

Where a picture can follow the reader's theme, show the ginger cat on dark and
the dark blue cat on light. Where there is only one picture, use ginger.

## The rules

- **Two whole tails**, never one that forks. They start together, low on the
  back and just above the floor, and rise on each side of the body.
- **A blue flame** on each tail. A game may recolor the flames and the eyes, for
  example on a blue background.
- **Big round eyes** in the color of the flames, with a tall pupil and a glint.
  Eyes that slant down to the nose look angry. Plain black ovals look like
  another famous cat.
- **A wide head**, with pointed cheeks and tall ears.
- **A light muzzle with a mouth**, wherever there is room for one.
- **A colored coat with stripes.** Never white, and never with a bow.
- **Five colors** a cat, no more.
- It still reads as this cat in one flat color.

## The colors

| | Outline, pupils, mouth | Coat | Stripes, ears | Muzzle, chest, paws | Nose | Flames, eyes | Glints |
|---|---|---|---|---|---|---|---|
| Ginger | `1d2b53` | `ffb45e` | `d9682b` | `fff1e8` | `d9682b` | `29adff` | `fff1e8` |
| Dark blue | `141a33` | `33407a` | `83769c` | `83769c` | `141a33` | `29adff` | `fff1e8` |
| Ginger, Pico-8 | `1d2b53` | `ffa300` | `ab5236` | `fff1e8` | `ab5236` | `29adff` | `fff1e8` |
| Dark blue, Pico-8 | `000000` | `1d2b53` | `83769c` | `83769c` | `000000` | `29adff` | `fff1e8` |

The Pico-8 coats are for games with the default palette: `gfx.tri_batch` can
only draw the palette's colors, and palette edits only recolor those. The
example games wear them.

![Both cats in 3D, from the front, the side and behind, drawn by nekomata](cat-3d.png)

## Changing the cat

[`scripts/cat_design.py`](../../scripts/cat_design.py) holds the points and
colors. The vector drawing and the polygons come straight from the points. The
3D model has the same tails, on a body with the same proportions, and the same
face and markings cut into its surface, so nothing stands off it from the side.
Only the sprite is drawn by hand, in the same file.

`just cat-art` writes every file again: the ones here, the engine's icon, the
logos and the examples' cats. `cat-3d.png` is a screenshot, so take a new one if
the model changes.

A script that needs the model can import the module: `mesh(GINGER_PICO8)`
returns its 1109 triangles, with a color for each.

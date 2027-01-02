# 45. The engine draws triangles, and Lua does the 3D maths

Date: 2026-12-29

## Status

Accepted.

## Context

A game could draw flat triangles one call at a time, and had to sort them itself. No
call put a texture on a triangle, so a Mode 7 floor, a wall or a textured model wasn't
possible (#624).

A prototype (#626) measured, on real machines, who should do the maths and how the
numbers should reach the engine. The goal was 2,000 textured triangles at 60 frames per
second, all of them moved in Lua every frame. CPU time per frame, in ms, with the depth
buffer:

| Where | Triangles | Tables | Number blocks | Mesh on the graphics card |
| --- | --- | --- | --- | --- |
| Linux desktop, Lua 5.5 | 2,001 | 1.21 | 0.39 | 0.15 |
| Linux desktop, LuaJIT | 2,001 | 0.83 | 0.30 | 0.11 |
| Claude desktop's built-in browser | 3,501 | 1.90 | 0.77 | 0.47 |
| Galaxy S23 | 2,001 | 3.80 | 1.17 | 0.63 |

A frame at 60 frames per second lasts 16.7 ms.

## Decision

**The engine gains one drawing call, `gfx.tri_batch`, and no 3D maths.** The game says
where each corner lands on screen and how far away it is. Matrices, a 3D camera and
meshes stay in Lua, in the game or in a library it copies in. nekomata stays a 2D engine
that can draw some 3D, and the part to build again elsewhere stays small.

**The numbers come in a plain, flat Lua table**, 16 per triangle, like a **sprite
batch**'s positions. Everything else is a field of an options table, so a new setting
doesn't change existing calls. An unknown field is an error, or a misspelled one would
quietly draw something else.

**The graphics card's depth buffer decides what is in front**, for all the batches of a
`_draw` together. 2D drawing ignores it. The engine only changes its drawing state around
a batch, so a 2D game pays nothing.

**A corner is handed over multiplied by its distance**, with a projection that divides it
again. The card then corrects the perspective of textures by itself. The **Camera**'s
offset is part of that projection. The one translation of ADR 0019 (the Camera) would be
added before the division, and so shrink with distance.

**The nearest distance is 1.** With WebGL 1, a web build's depth buffer had only 16 bits. In
Chromium, a nearest distance of 0.1 made surfaces 0.5 units apart show through each other.
Since the move to WebGL 2 it has 24 bits, as everywhere else. The distance stays 1, because
games are made for it. Whatever is nearer than 1 is cut away.

**A texture repeats, and can be one rectangle of its picture.** The shader does both,
because no graphics card can repeat a part of a picture. `u, v` count from the rectangle's corner, and no pixel outside it is ever
read. Before a triangle is handed over, its `u, v` are brought near the texture's start,
where a float is still exact, and a thousandth of a pixel inwards, so an edge from `0` to
`16` shows exactly those 16 pixels. Where one triangle repeats the texture over thousands
of pixels, floats are coarser there and it goes further inwards, by at most half a pixel. A
triangle whose three corners share a `u` or a `v` shows the one pixel that number is in.

**A wrong option is an error, but a rectangle that leaves the picture draws nothing**,
like a sprite index past the end of the sheet. A picture can shrink in a live reload, and
that must not stop the game.

**With an alpha below 1, a batch doesn't write its depth.** What is in front hides it, and
it hides nothing. The game draws its see-through batches last, because the engine doesn't
sort.

**The fog is in the engine**, because only the graphics card knows each pixel's distance.
Lua could only fade whole triangles, and a palette has no colors in between.

## Considered options

- **Number blocks**, Picotron's userdata: rows of numbers outside Lua's tables, with maths
  over all of them in one call. About a third of the CPU time of tables. But tables reach
  the goal, and blocks are a new kind of object with its own functions to learn. A game
  that needs far more triangles would be a reason to look again.
- **Meshes and matrices on the graphics card**: by far the least CPU time. But the engine
  would own meshes, matrices and a 3D camera, and Lua could no longer bend or build a
  shape freely each frame.
- **Sorting each batch from back to front** instead of a depth buffer: about as fast. But
  triangles that cross look wrong, and so do two batches that overlap.
- **A batched `gfx.tri_fill`**: refused before (`.out-of-scope/`), because it would only
  save the calls. This call draws what no plain call can.

ADR 0007 asks a performance change to gain 10% on the cat benchmark. That rule doesn't
apply here: this is a new ability, not a faster form of an old one.

## Consequences

- A game that wants 3D needs some maths, or a library.
- On the web, surfaces that almost touch show through each other sooner than on the
  desktop: 0.1 units apart at a distance of 87 in Chromium.
- raylib only clears the color and the depth together, so `gfx.clear` empties both.
- Each batch is at least one draw call of its own, so a scene should use few textures.

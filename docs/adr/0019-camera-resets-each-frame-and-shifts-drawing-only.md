# 19. The Camera resets each frame and shifts drawing only

Date: 2026-12-14

## Status

Accepted.

## Context

Games whose world is bigger than the **game resolution** subtract a scroll
offset from every `gfx` call by hand (#145). Pico-8, the API most porters
know, has a `camera(x, y)` that persists until changed. Nekomata's
**render target** is also read back (`gfx.get_px`), and mouse and **touch
point** coordinates are reported in **game-space pixels**.

## Decision

**`gfx.camera(x, y)` sets the Camera for the rest of the current `_draw`
only.** The Camera is back at the origin at the start of every `_draw`, on
Reset and on live reload. `gfx.camera()` resets it mid-frame, so a HUD is
drawn after the world in the same `_draw`. It returns the previous
whole-pixel `x, y`.

**Only drawing is shifted.** `gfx.clear` fills the whole render target.
`gfx.get_px` reads unshifted render-target pixels. Mouse and touch
coordinates stay unshifted, and the engine has no world-space conversion.
Screen shake stays a jolt of the presented render target, on top of the
Camera.

**It is one translation around `_draw`.** The engine pushes a translation
before calling `_draw` and pops it after the call, even when `_draw`
raises, so the flash and debug overlays and the pause menu are never
shifted. A mid-frame `gfx.camera` replaces that translation instead of
stacking another. No drawing function knows about the Camera.

## Considered options

- **A persistent Camera, as in Pico-8.** A HUD drawn with a forgotten reset
  would scroll away, and that leaks from frame to frame. The Pico-8 shim
  keeps Pico-8's persistence by storing the value itself and re-applying it
  in its draw wrappers.
- **`get_px` through the Camera.** `get_px` reads the previous frame, which
  was drawn at the previous frame's Camera, and it also runs in `_update`,
  where no Camera applies. It would be off by the scroll delta while the
  world scrolls.
- **Each drawing function adds the offset.** That would mean about 25
  functions to keep in step, and a missed one is a silent bug.

## Consequences

- Picking world objects under the cursor means adding the Camera position
  to the mouse position. The scrolling example shows how.
- The stub-parity test also checks the `gfx` table as `_draw` sees it,
  because `gfx.camera` exists only there.
- One drawing function does know about the Camera since ADR 0045:
  `gfx.tri_batch` puts the offset in its own projection and takes this
  translation out while it draws. A translation would be added before the
  division by distance, and so shrink with distance.

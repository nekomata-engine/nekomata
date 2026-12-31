# Graphics

Draws to the screen. Positions are in game-space pixels (320×180). Colors are
palette slot indices `1..16`; use the named constants.

Every `gfx` drawing call below, except `spr_batch` and `tri_batch`, takes an
optional trailing `alpha` (opacity in `0..1`); omit it or pass `1.0` for a fully
opaque draw. This includes `text`, `spr`, and `sspr` as well as the shape
primitives. `tri_batch` takes its `alpha` in its options.

- `gfx.clear(color)` — fill the screen, whatever the Camera. It also empties the
  depth of the [triangle batches](3d.md).
- `gfx.camera(x?, y?)` — set the Camera for the rest of this `_draw`; see
  "Scrolling with the Camera" below.
- `gfx.rect(x, y, w, h, color, alpha?)` — 1-pixel rectangle outline.
- `gfx.rect_fill(x, y, w, h, color, alpha?)` — filled rectangle.
- `gfx.rect_ex(x, y, w, h, thickness, color, alpha?)` — rectangle outline with a
  custom stroke thickness in pixels.
- `gfx.circ(x, y, r, color, alpha?)` — 1-pixel circle outline centered at
  `(x, y)`.
- `gfx.circ_fill(x, y, r, color, alpha?)` — filled circle centered at `(x, y)`.
- `gfx.circ_ex(x, y, r, thickness, color, alpha?)` — circle outline with a
  custom stroke thickness. Stroke is centered on the nominal radius, so stacking
  three `circ_ex(x, y, r, 1, c)` / `circ_ex(x, y, r-1, 1, c)` /
  `circ_ex(x, y, r-2, 1, c)` calls produces flush concentric rings with no gaps
  — fixes the rounding-gap issue you get layering plain `gfx.circ` calls at
  adjacent radii.
- `gfx.line(x1, y1, x2, y2, color, alpha?)` — 1-pixel line from `(x1, y1)` to
  `(x2, y2)`.
- `gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)` — line with a custom
  thickness in pixels.
- `gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)` — 1-pixel triangle outline
  from three points. For a thicker outline, draw three `gfx.line_ex` calls.
- `gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)` — filled triangle from
  three points. Vertex order doesn't matter; the winding is corrected for you so
  arrows, spaceship nosecones, and the like just draw regardless of how you laid
  out the points.
- `gfx.px(x, y, color, alpha?)` — set a single pixel.
- `gfx.get_px(x, y)` returns `(r, g, b, palette_index)` for the pixel at
  `(x, y)` on the most recently rendered frame. `palette_index` is the 1-based
  slot for an exact RGB match or `nil` for off-palette colors. All four returns
  are `nil` for off-screen coordinates, on the very first frame (before
  anything has been drawn), and for a game's first-ever call when it comes from
  `_draw` (capture starts on first use; calls from `_update` always see the
  previous frame). Reads reflect the previous frame's finished image,
  so they don't see in-progress draws inside the current `_draw`. The classic
  use is collision-by-color: paint walls into the framebuffer with a known
  color, then consult `gfx.get_px` on the proposed destination in `_update`.
  `x, y` are unshifted screen pixels, like the mouse: the Camera doesn't move
  them.
  **Performance**: this is expensive, especially on web. Once a game calls it,
  the engine copies every frame back from the GPU (games that never call it
  skip that copy). Use it with care.
- `gfx.text(text, x, y, color, alpha?)` — bundled monogram font (5×7 pixel font,
  12 px line height; its glyph coverage is under [Credits](credits-and-license.md#credits)), or your
  custom font if a `font.png` is present at the project root (see
  [Custom fonts](fonts.md)). To measure text, use
  `neko.measure_text`, which can run in any callback, including `_init`.
- `gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing)` — extended
  `text`:
  - `scale` (number) — font-size multiplier. **Use integers** (`1`, `2`, `3`)
    for crisp text since atlas-baked fonts use POINT filtering and integer
    scales preserve the pixel-art look. Fractional values blur.
  - `rotation` (number) — radians. `0` is no rotation. Use `math.rad(45)` for
    literal-degree values. Rotation pivots around the **center** of the
    unrotated, spaced bounding box; `(x, y)` stays the top-left when
    `rotation = 0`.
    Useful for juice: wiggling subtitles, tilted labels, score popups.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
    Use for fade-in/out, dimmed UI, ghosted previews.
  - `spacing` (number) — **letter spacing**: extra pixels after each glyph, in
    font pixels, so it's multiplied by `scale`. `0` for none; negative values
    tighten (`-1` at scale 2 pulls glyphs 2 screen pixels closer). Integers stay
    crisp at integer scales; fractional values blur. Required: code written for
    the 7-argument form fails with an "argument #8" error; add a trailing `0`.
- `gfx.spr(index, x, y, alpha?)` — draw the 16×16 sprite at `index` (1 =
  top-left) from `sprites.png`. Native size, no flips, no rotation, no tint;
  opaque unless you pass `alpha`.
- `gfx.spr_batch(index, positions)` — a **sprite batch**: draws the sprite at
  `index` once per point in `positions`, a flat table `{x1, y1, x2, y2, ...}`
  of top-left corners. Each copy lands on exactly the pixel `gfx.spr` would put
  it on (positions round the same way). One call pays the per-call cost once,
  so thousands of identical sprites (particles, bullets, crowds) are cheaper
  than a `gfx.spr` each; reuse one table across frames rather than building a
  new one. An empty table draws nothing, as does an out-of-range `index`. An
  odd number of values, or a value that isn't a number, raises an error.
  ```lua
  local pos = State.pos -- reused: {x1, y1, x2, y2, ...}
  for i, b in ipairs(State.bullets) do
    pos[2 * i - 1], pos[2 * i] = b.x, b.y
  end
  for i = #pos, 2 * #State.bullets + 1, -1 do pos[i] = nil end -- drop stale
  gfx.spr_batch(BULLET, pos)
  ```
- `gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)` — extended
  `spr`. All eight args required:
  - `flip_x` / `flip_y` (boolean) — mirror left/right or top/bottom.
  - `rotation` (number) — radians. `0` is no rotation. Use `math.rad(45)` for
    literal-degree values. Rotation pivots around the **center** of the sprite;
    `(x, y)` stays the top-left of the unrotated bounding box.
  - `tint` (palette color) — multiplied over the sprite. `gfx.COLOR_TRUE_WHITE`
    is the identity (no recolor). Other colors recolor the sprite (e.g.
    `gfx.COLOR_RED` for a hit flash). `gfx.COLOR_WHITE` is not the identity: it
    is slightly warm (see [`gfx.COLOR_TRUE_WHITE`](#graphics)). Multiplicative semantics, so this can't produce a
    full-white silhouette: for that, use a shader or draw a colored rect on top.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
- `gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha)` —
  extended sprite batch: `gfx.spr_batch`'s `positions` with `gfx.spr_ex`'s
  flip, rotation, tint and alpha, shared by every copy in the call. Each copy
  looks exactly like `gfx.spr_ex` with the same values at that point: it
  rotates around its own centre, and its point is the top-left of the unrotated
  bounding box. All seven args required. `positions` follows the
  `gfx.spr_batch` rules (rounding, empty table, odd-count error).
  ```lua
  gfx.spr_batch_ex(SPARK, State.spark_pos, false, false, neko.elapsed, gfx.COLOR_YELLOW, 0.6)
  ```
- `gfx.tri_batch(triangles, options?)` — a **triangle batch**: draws many
  triangles in one call, flat or textured, each hiding what is farther away. It
  is how a game draws 3D; see
  [3D with a triangle batch](3d.md).
- `gfx.get_spr_px(index, x, y)` returns `(r, g, b, palette_index)` for a pixel
  inside the `index` sprite cell on `sprites.png`. `index` is 1-based (same
  shape as `gfx.spr`); `(x, y)` is the offset inside the cell, with `(0, 0)` as
  that cell's top-left. All four returns are `nil` for an out-of-range index,
  out-of-cell coordinates, a project with no `sprites.png`, or a fully
  transparent source pixel (`gfx.spr` draws alpha-keyed, so a transparent pixel
  reads as "nothing here" rather than as its backing RGB). Unlike `gfx.get_px`,
  sprite reads are deterministic and unaffected by draw order: useful for
  pixel-perfect sprite collision and for levels where you paint the layout into
  the sheet and scan it at startup to spawn entities.
- `gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)` — draw an arbitrary
  `(sx, sy, sw, sh)` rectangle from `sprites.png` at `(dx, dy)` at original
  size; opaque unless you pass `alpha`.
- `gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
  — extended `sspr`: stretches to `(dw, dh)`, flips per the booleans, then
  rotates / tints / sets alpha. Same semantics as `spr_ex`. All thirteen args
  required.
- **Images**: PNGs of any size in an `images/` folder, drawn by name with no
  grid and no sprite index. The name is the file name without `.png`, so
  `images/title.png` is `"title"`. Use them for backgrounds, title cards,
  portraits and anything not cut to the sprite grid. The draw calls mirror the
  sprite ones and share their filtering, tint, alpha, flip and rotation around
  the centre. Drawing a missing image does nothing. Names are case-sensitive;
  in dev mode a name that only matches with different casing logs a warning.
  - `gfx.img(name, x, y, alpha?)` — draw the whole image at its native size.
  - `gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)` — like
    `spr_ex`, for an image.
  - `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?)` — like `sspr`: a
    source rect of the image at 1:1.
  - `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
    — like `sspr_ex`, for an image.
  - `gfx.img_size(name)` — the image's width and height, or `nil, nil` when
    there's no such image.
  - `gfx.has_img(name)` — `true` when `images/<name>.png` exists.

  Images are exported with the game. In `nekomata dev`, saving, adding or
  deleting a PNG reloads only that image. See
  [`examples/images`](https://github.com/nekomata-engine/nekomata/tree/main/examples/images).
- `gfx.COLOR_BLACK`, `COLOR_DARK_BLUE`, `COLOR_DARK_PURPLE`, `COLOR_DARK_GREEN`,
  `COLOR_BROWN`, `COLOR_DARK_GRAY`, `COLOR_LIGHT_GRAY`, `COLOR_WHITE`,
  `COLOR_RED`, `COLOR_ORANGE`, `COLOR_YELLOW`, `COLOR_GREEN`, `COLOR_BLUE`,
  `COLOR_INDIGO`, `COLOR_PINK`, `COLOR_PEACH` — palette slot indices `1..16`,
  matching `gfx.spr` and Lua's array convention. The RGB at each slot is the
  default Pico-8 palette unless a `palette.png` overrides it (see [Palettes](palettes.md)). The
  constants are slot indices, not RGB promises: if you swap palettes,
  `gfx.COLOR_RED` still resolves through slot 9, but its actual color depends on
  the active palette.
- `gfx.COLOR_TRUE_WHITE` — slot `0`, pure `(255, 255, 255)`. Off-palette: stays
  pure white even when a `palette.png` is loaded. Use as the identity tint for
  `gfx.spr_ex` / `gfx.sspr_ex` when you want sprites to draw with their source
  colors untouched. The Pico-8 `gfx.COLOR_WHITE` is slightly warm
  (`255, 241, 232`) and will tint sprites a touch peachy if you pass it as the
  tint: use it on purpose for a paper-aged look, but `gfx.COLOR_TRUE_WHITE` is
  the no-op.
  (Indices below `0` or above the active palette's length render as magenta as
  an obvious "unknown color" sentinel.)

The `_ex` variants pack every power-arg into one fixed signature instead of
trailing optionals. With a single `_ex` per primitive there's exactly one
decision per draw ("simple or extended?"). If you want shorter call sites, write
a thin wrapper.

## Scrolling with the Camera

A world bigger than the screen is drawn through the **Camera**: the world
position drawn at the screen's top-left. Call `gfx.camera(x, y)` at the top of
`_draw` and every drawing call after it is shifted by `-x, -y`, so the world is
drawn in world coordinates. `gfx.camera()` with no arguments puts it back at
the origin for the HUD:

```lua
function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.camera(State.cam.x, State.cam.y)
  draw_world()
  gfx.camera() -- HUD from here on
  gfx.text("score " .. State.score, 2, 2, gfx.COLOR_WHITE)
end
```

- The Camera starts every `_draw` at the origin (and after Reset or a live
  reload), so call it every frame. A forgotten reset never leaks into the next
  frame's HUD.
- Positions are rounded to whole pixels, so sprites don't shimmer while
  scrolling. Keep fractional camera positions in your own state if you smooth
  them; negative positions work.
- Set `pixel_perfect = true` in `_config` for a scrolling game. At a
  fractional window scale some game pixels are a screen pixel taller or wider
  than others, and scrolling makes those rows shimmer.
- It returns the previous whole-pixel `x, y`, so drawing code can restore it:
  `local px, py = gfx.camera(); draw_hud(); gfx.camera(px, py)`.
- Pass both `x` and `y`, or neither; anything else is an error.
- Only drawing moves. `gfx.clear` fills the whole screen, `gfx.get_px` reads
  unshifted screen pixels, and `input.mouse` and touch points stay in screen
  pixels. Add the Camera position to the mouse to find the world point under
  the cursor. `effect.screen_shake` still shakes on top.
- Position only: no zoom or rotation.

To follow a player, keep a `util.camera_follow` in `State` (see
"Camera follow" under `util`), advance it in `_update`, and pass its `x, y` to
`gfx.camera`.

[`examples/scrolling`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scrolling)
follows a player across a level wider than the screen with a camera follow,
draws a HUD, and picks world objects with the mouse.

## Scaling sprites

There's no scale param on `spr` / `spr_ex` as those are fixed at the native
sprite size. To draw a sprite scaled, use `sspr_ex` with a destination size that
differs from the source size:

```lua
-- Draw sprite index 1 (16×16) at 2x scale at (x, y).
local sz = neko.SPRITE_SIZE
gfx.sspr_ex(0, 0, sz, sz, x, y, sz * 2, sz * 2, false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
```

If you find yourself reaching for variants often, wrap them. These three helpers
cover most games:

```lua
-- Scaled draw of a source rect on the sheet. Doesn't go through `spr`
-- indexing — pick the source rect yourself with the sheet editor.
function sspr_scaled(sx, sy, sw, sh, dx, dy, scale)
  gfx.sspr_ex(
    sx, sy, sw, sh,
    dx, dy, sw * scale, sh * scale,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0
  )
end

-- Sprite by 1-based index with rotation around its center, native size.
function spr_rot(index, x, y, rotation)
  gfx.spr_ex(index, x, y, false, false, rotation, gfx.COLOR_TRUE_WHITE, 1.0)
end

-- Sprite by 1-based index with a tint applied, native size.
function spr_tinted(index, x, y, tint)
  gfx.spr_ex(index, x, y, false, false, 0, tint, 1.0)
end
```

The engine intentionally doesn't ship these as every game has slightly different
conventions (whether scale should be integer-only, whether rotation centers
somewhere other than the middle, whether tinted draws also need alpha), and
forcing one shape on everyone hurts more than it helps. Copy and adapt.

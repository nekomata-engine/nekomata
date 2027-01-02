# Graphics

The `gfx` table draws to the screen: shapes, text, sprites and images. It also has
the Camera, which scrolls a world bigger than the screen.

```lua
function _init()
  State = { x = 40 }
end

function _update(dt)
  State.x = (State.x + 30 * dt) % neko.GAME_W
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(0, 140, neko.GAME_W, 40, gfx.COLOR_DARK_GREEN)
  gfx.circ_fill(State.x, 130, 10, gfx.COLOR_YELLOW)
  gfx.text("Hello!", 4, 4, gfx.COLOR_WHITE)
end
```

These rules hold for all of `gfx`:

- **Where.** The drawing calls and `gfx.camera` exist only inside `_draw`. In `_init`
  or `_update` they raise an error.
- **Positions** are in game-space pixels, from the top-left. The screen is 320×180
  unless `_config` [says otherwise](game-loop.md#_config). Positions are rounded to
  whole pixels, except in `gfx.tri_batch`.
- **Colors** are numbers, best written as the [constants](#colors) below.
- **`alpha`** is the opacity, from `0` (invisible) to `1` (opaque). Where it is
  written `alpha?`, you can leave it out for an opaque draw.
- **The `_ex` functions** are the extended ones. They take every argument, and only a
  shape's `alpha` can be left out. If you use the same values often, write a small
  function of your own around the call.
- **`rotation`** is in radians, and `0` is no rotation. Use `math.rad(45)` to write
  degrees. The picture or text turns around its **center**, and `x, y` is where its
  top-left would be without the rotation.
- **`tint`** is a color that the picture is multiplied by, such as `gfx.COLOR_RED` for
  a hit flash. `gfx.COLOR_TRUE_WHITE` changes nothing. A tint can't turn a sprite all
  white: use a [shader](shaders.md), or draw a colored rectangle on top.

`gfx.tri_batch` has its own chapter, [3D](3d.md), and so do `gfx.shader_set` and
`gfx.shader_uniform`, [Shaders](shaders.md).

## Colors

A color is the number of a slot in the palette, starting at 1. The constants name the
16 slots of the default palette, Pico-8's:

| Slot | Constant | Slot | Constant |
| ---: | --- | ---: | --- |
| 1 | `gfx.COLOR_BLACK` | 9 | `gfx.COLOR_RED` |
| 2 | `gfx.COLOR_DARK_BLUE` | 10 | `gfx.COLOR_ORANGE` |
| 3 | `gfx.COLOR_DARK_PURPLE` | 11 | `gfx.COLOR_YELLOW` |
| 4 | `gfx.COLOR_DARK_GREEN` | 12 | `gfx.COLOR_GREEN` |
| 5 | `gfx.COLOR_BROWN` | 13 | `gfx.COLOR_BLUE` |
| 6 | `gfx.COLOR_DARK_GRAY` | 14 | `gfx.COLOR_INDIGO` |
| 7 | `gfx.COLOR_LIGHT_GRAY` | 15 | `gfx.COLOR_PINK` |
| 8 | `gfx.COLOR_WHITE` | 16 | `gfx.COLOR_PEACH` |

- With [your own palette](palettes.md), the constants keep their slots, but the slots
  have your colors: `gfx.COLOR_RED` is then whatever is in slot 9.
- `gfx.COLOR_TRUE_WHITE` is slot `0`: pure white, `(255, 255, 255)`, with every
  palette. Use it as the tint that keeps a sprite's own colors. `gfx.COLOR_WHITE` is
  slightly warm in the default palette, `(255, 241, 232)`, so as a tint it turns
  sprites a little peach.
- A number below `0` or above the palette's last slot draws in magenta, so that you
  notice it.

## Screen and Camera

- `gfx.clear(color)`: fills the whole screen, wherever the Camera is. It also empties
  the depth of the [triangle batches](3d.md#good-to-know).
- `gfx.camera(x?, y?)`: shifts everything drawn after it in this `_draw`. See
  [Scrolling with the Camera](#scrolling-with-the-camera).

## Shapes

- `gfx.px(x, y, color, alpha?)`: one pixel.
- `gfx.line(x1, y1, x2, y2, color, alpha?)`: a line, 1 pixel thick.
- `gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)`: a line with a thickness in
  pixels.
- `gfx.rect(x, y, w, h, color, alpha?)`: the outline of a rectangle, 1 pixel thick.
- `gfx.rect_fill(x, y, w, h, color, alpha?)`: a filled rectangle.
- `gfx.rect_ex(x, y, w, h, thickness, color, alpha?)`: the outline of a rectangle, with
  a thickness in pixels.
- `gfx.circ(x, y, r, color, alpha?)`: the outline of a circle around `(x, y)`, 1 pixel
  thick.
- `gfx.circ_fill(x, y, r, color, alpha?)`: a filled circle around `(x, y)`.
- `gfx.circ_ex(x, y, r, thickness, color, alpha?)`: the outline of a circle, with a
  thickness in pixels. Half of it is inside the radius and half outside. So circles
  with a thickness of 1 and the radii `r`, `r - 1` and `r - 2` touch each other, while
  circles drawn with `gfx.circ` can leave gaps.
- `gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)`: the outline of a triangle, 1 pixel
  thick. For a thicker one, draw three `gfx.line_ex`.
- `gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)`: a filled triangle. The points
  can go in any order.

## Text

- `gfx.text(text, x, y, color, alpha?)`: draws text with its top-left at `(x, y)`. The
  text can be any value: numbers, booleans and `nil` are shown as `tostring` writes
  them.
- `gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing)`: text with a size, a
  rotation and letter spacing.
  - `scale` multiplies the font's size. **Use whole numbers** (`1`, `2`, `3`): others
    blur the letters.
  - `spacing` is the number of extra pixels after each letter, multiplied by `scale`.
    `0` adds none, and a negative number pulls the letters together: `-1` at scale 2
    moves them 2 pixels closer. At a whole `scale`, whole numbers stay sharp and others
    blur. It is required.

The font is monogram, with letters of 5×7 pixels and lines of 12, unless the project
has [its own](fonts.md). [Credits](credits-and-license.md#credits) says which letters
it has. To measure text, use [`neko.measure_text`](saves-and-menu.md), which works in
every callback.

### Large text

In a game of a [high resolution](game-loop.md#another-resolution), the built-in font is
tiny at its own size. `gfx.text_ex` draws it larger, and it stays sharp at every whole
`scale`. At 6, a 1920x1080 game has text as large as `gfx.text` draws in a 320x180 one:

```lua
function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  local scale = neko.GAME_H // 180 -- 6 at 1920x1080
  gfx.text_ex("SCORE 10", 4 * scale, 4 * scale, scale, 0, gfx.COLOR_WHITE, 1, 0)
end
```

`neko.measure_text("SCORE 10", scale)` gives its size. Letters with more detail need a
[font of your own](fonts.md), baked at a larger size.

## Sprites

Sprites come from `sprites.png`, next to your `main.lua`. It is cut into cells of 16×16
pixels, or of [`sprite_size`](game-loop.md#_config). A sprite's `index` is its cell: 1
is the top-left one, and they count to the right, then down. An index with no cell
draws nothing. Transparent pixels stay transparent.

- `gfx.spr(index, x, y, alpha?)`: draws a sprite with its top-left at `(x, y)`.
- `gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)`: a sprite with
  flips, a rotation and a tint. `flip_x` mirrors it left to right, and `flip_y` top to
  bottom. Both are booleans.
- `gfx.spr_batch(index, positions)`: a **sprite batch**. It draws one sprite at many
  places, which costs less than a `gfx.spr` for each. `positions` is a flat table of
  top-left corners, `{x1, y1, x2, y2, ...}`. An empty table draws nothing. An odd
  number of values, or a value that isn't a number, raises an error. It takes no
  `alpha`.
- `gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha)`: a sprite
  batch with the arguments of `gfx.spr_ex`, the same for every copy. Each copy turns
  around its own center.
- `gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)`: draws any rectangle of `sprites.png` at
  `(dx, dy)`, at its own size. `sx, sy` is its top-left on the sheet and `sw, sh` its
  size, in pixels.
- `gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`:
  draws a rectangle of `sprites.png` stretched to `dw, dh`, then flipped, turned and
  tinted like `gfx.spr_ex`.

Keep the table of a sprite batch from frame to frame, and remove what is left over when
there are fewer copies than before:

```lua
local BULLET = 1

function _init()
  State = { bullets = { { x = 20, y = 30 }, { x = 60, y = 50 } }, pos = {} }
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local pos = State.pos
  for i, b in ipairs(State.bullets) do
    pos[2 * i - 1], pos[2 * i] = b.x, b.y
  end
  for i = #pos, 2 * #State.bullets + 1, -1 do pos[i] = nil end
  gfx.spr_batch(BULLET, pos)
end
```

## Images

An image is a PNG of any size in the `images/` folder. Use images for backgrounds,
title cards, portraits and anything else that doesn't fit the sprite grid. An image's
name is its file name without `.png`: `images/title.png` is `"title"`.

- `gfx.img(name, x, y, alpha?)`: draws the whole image at its own size.
- `gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)`: like `gfx.spr_ex`.
- `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?)`: draws a rectangle of the image
  at its own size, like `gfx.sspr`.
- `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`:
  like `gfx.sspr_ex`.
- `gfx.img_size(name)`: returns the image's width and height, or `nil, nil` when there
  is no such image.
- `gfx.has_img(name)`: `true` when there is an image with that name.

The last two work in every callback. Drawing a missing image does nothing. Upper and
lower case matter in a name: in `nekomata dev`, a name that is wrong only in that gives a
warning.

In `nekomata dev`, saving, adding or deleting a PNG reloads only that image.
`nekomata export` includes the images.
[`examples/images`](https://github.com/nekomata-engine/nekomata/tree/main/examples/images)
shows all of these calls.

## Reading pixels

Both functions work in `_update` and `_draw`, but not in `_init`. They return
`r, g, b, palette_index`. The index is the palette slot with exactly that color, or
`nil` when no slot has it.

- `gfx.get_spr_px(index, x, y)`: a pixel of a sprite in `sprites.png`. `(0, 0)` is the
  top-left of the sprite's cell. What was drawn doesn't matter. Use it for collisions
  that follow a sprite's shape, or for a level painted in the sheet: read it on the
  first `_update` and create what it shows. It returns four `nil`s for a transparent
  pixel, an index with no cell, a place outside the cell, or a project with no
  `sprites.png`.
- `gfx.get_px(x, y)`: a pixel of the screen, **as it was in the last frame**. What this
  `_draw` has drawn so far isn't in it. `x, y` are screen pixels, like the mouse's: the
  Camera doesn't move them. It is [slow](#performance). It returns four `nil`s for a
  place outside the screen, and before anything was drawn. The game's first call does
  too when it comes from `_draw`; from `_update` it works at once.

`gfx.get_px` can do collisions by color: draw the walls in one color, and in `_update`
look at the place where the player wants to go.

## Scrolling with the Camera

A world bigger than the screen is drawn through the **Camera**: the place in the world
that is at the screen's top-left. Call `gfx.camera(x, y)` at the top of `_draw`, then
draw the world with the positions things have in it. `gfx.camera()` without arguments
goes back to `0, 0`, to draw the score and the rest that stays in place:

```lua
function _init()
  State = { cam = { x = 0, y = 0 }, score = 0 }
end

function _update(dt)
  State.cam.x = State.cam.x + 20 * dt
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.camera(State.cam.x, State.cam.y)
  for x = 0, 2000, 50 do
    gfx.rect_fill(x, 100, 20, 20, gfx.COLOR_GREEN) -- the world
  end
  gfx.camera() -- from here on, positions on the screen
  gfx.text("score " .. State.score, 2, 2, gfx.COLOR_WHITE)
end
```

- Every `_draw` starts with the Camera at `0, 0`, so call it each frame.
- The Camera's position is rounded to whole pixels, so sprites don't shimmer while they
  scroll. Keep the fractions in `State` if you move it smoothly. Negative positions
  work.
- Set `pixel_perfect = true` in [`_config`](game-loop.md#_config) for a scrolling game.
  Otherwise some game pixels can be a screen pixel larger than others, and those rows
  shimmer while scrolling.
- It returns the position it had before, in whole pixels, so a function can put it
  back: `local px, py = gfx.camera(); draw_hud(); gfx.camera(px, py)`.
- Pass both `x` and `y` or neither. Anything else raises an error.
- Only drawing moves. `gfx.clear` and `gfx.get_px` ignore the Camera, and the mouse and
  touch points stay in screen pixels. Add the Camera's position to the mouse's to get
  the place in the world under the cursor. `effect.screen_shake` still shakes the
  picture.
- It can't zoom or rotate.

To follow a player, use [`util.camera_follow`](util.md).
[`examples/scrolling`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scrolling)
does that in a level wider than the screen, with a HUD, and picks objects with the
mouse.

## Scaling sprites

`gfx.spr` and `gfx.spr_ex` draw a sprite at its own size. To scale one, use
`gfx.sspr_ex` with a larger or smaller `dw, dh`. These helpers cover most games. Copy
them into yours and change them as you need:

```lua
-- A rectangle of the sheet, scaled.
local function sspr_scaled(sx, sy, sw, sh, dx, dy, scale)
  gfx.sspr_ex(
    sx, sy, sw, sh,
    dx, dy, sw * scale, sh * scale,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0
  )
end

-- A sprite turned around its center.
local function spr_rot(index, x, y, rotation)
  gfx.spr_ex(index, x, y, false, false, rotation, gfx.COLOR_TRUE_WHITE, 1.0)
end

-- A sprite with a tint.
local function spr_tinted(index, x, y, tint)
  gfx.spr_ex(index, x, y, false, false, 0, tint, 1.0)
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local size = neko.SPRITE_SIZE
  sspr_scaled(0, 0, size, size, 20, 20, 2) -- sprite 1, twice as large
  spr_rot(1, 80, 20, math.rad(45))
  spr_tinted(1, 120, 20, gfx.COLOR_RED)
end
```

## Performance

- **`gfx.get_px` is slow**, most of all on the web. After a game's first call, the engine
  copies every frame back from the graphics card. To read your own sprites, use
  `gfx.get_spr_px`, which is cheap.
- For thousands of copies of one sprite, such as particles, bullets or crowds, use
  `gfx.spr_batch`.
- [How much fits in a frame](debugging.md#how-much-fits-in-a-frame) has the number of
  sprites, shapes and labels that devices can draw.

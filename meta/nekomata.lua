---@meta
-- Nekomata API stubs for lua-language-server.
-- Declarations only; this file is never executed by the runtime.
--
-- In the order you need things while building a game. A line that starts
-- with `-- ## ` is the title of the group below it, up to the next title.
-- Keep a blank line on both sides of it, or code editors show it in the
-- hover text of the declaration below.
--
-- The manual's cheatsheet is made from this file: from the titles, and from
-- the first sentence of each comment. Run `just cheatsheet` after a change.

-- ## Callbacks

---Called once when the game starts, and on every reset. Use for loading
---assets and initializing state.
function _init() end

---Called every frame before `_draw`, to update the game by `dt` seconds.
---@param dt number  delta-time: seconds since last frame
function _update(dt) end

---Called every frame after `_update`, to draw; `dt` is the time since the
---last frame.
---@param dt number  delta-time: seconds since last frame
function _draw(dt) end

-- ## Config

---Optional: returns the game's settings, read once before the window opens.
---@return Nekomata.Config?
function _config() end

---What `_config()` returns; a field left out keeps the engine's default.
---Only `game_id` is required, and only if you call `neko.save` or
---`neko.load`.
---@class Nekomata.Config
---@field name? string  the game's name (default: the project's folder name). Window title, macOS .app bundle directory, and (slugged) archive/binary names on `nekomata export`
---@field pixel_perfect? boolean true = only whole-number scales, with bars around the game (default false). false = any scale that fits the window while preserving aspect ratio. A game larger than the window is shrunk to fit it either way
---@field game_id? string  reverse-DNS identifier (e.g. "com.you.mygame"), required for save/load
---@field icon? integer  the sprite used as the window icon, by its index (default: the Nekomata cat). 1-based into sprites.png, as in gfx.spr
---@field game_width? number  game render width in pixels (default 320). Supported up to 3840, or 2160 in an upright game
---@field game_height? number  game render height in pixels (default 180). Supported up to 2160, or 3840 in an upright game
---@field sprite_size? integer  side length, in pixels, of one cell in sprites.png (default 16). Drives gfx.spr indexing, the sheet editor's grid, and the window-icon slicer. sprites.png must be a multiple of this value on both axes. Keep sprites.png within 8192px on each axis: GPUs cap texture size (often 8192 on web and older hardware), and sprites past the limit render as black squares. Lay many frames out as a grid of rows, not one very wide row; the engine warns at load when a sheet is too large.
---@field pause_menu? boolean  false = no built-in pause menu, so the game can have its own (default true). true = the engine handles Esc/P/Enter/Start, and Back on Android, to open it; false = those keys flow through to user code. With it off you also give up keyboard remap UI, the Input Tester, and gamepad-driven menu nav. `neko.menu_item` registrations no longer render. Suitable for keyboard-driven prototypes.
---@field initial_fullscreen? boolean  true = fullscreen on a player's first run (default false: a window). Only the default: once the player toggles fullscreen, their saved choice wins.
---@field pause_on_focus_lost? boolean  false = keep updating while another window is in front (default true). true = `_update` stops while the window is unfocused, resuming on refocus; `_draw` keeps running and audio keeps playing. Either way the gamepad is ignored while unfocused.
---@field network? boolean  true = the game may open connections with `net.connect` (default false)
---@field max_fps? integer  the most frames per second the game runs, a positive whole number (default 60). No uncapped value. `dt` stays the real frame time, so game speed doesn't depend on it. Applied on every platform. On web, frames run on a subset of the display's refreshes, so where the refresh rate isn't a multiple of the cap (144 Hz at 60) frames show for an uneven number of refreshes, a slight judder; a display slower than the cap runs at its own rate
---@field default_keys? Nekomata.DefaultKeys  the keys players start with, e.g. `{ BTN1 = "K", BTN2 = "L" }` (default: the engine's keys). An action left out keeps the engine's key, unless another action takes it here. The player's own remaps win, and resetting them returns to these. A mistake is reported and skipped
---@field default_pad? Nekomata.DefaultPad  the gamepad buttons players start with, e.g. `{ L2 = "R2", R2 = "L2" }` (default: the engine's). Works as `default_keys` does for keys. Buttons are named by their place on the pad, so an action listed here fires from the same place on every pad, with no Nintendo swap
---@field action_names? Nekomata.ActionNames  what the game calls its actions, e.g. `{ L1 = "Left arm", BTN1 = "Start" }` (default: their own names). Configure Keys, Configure Gamepad and the Input Tester show these names, and only the actions listed here. BTN1 and BTN2 always show, because the pause menu uses them. Everywhere else an action keeps its own name. A mistake is reported and skipped (default: all 13 actions show)
---@field touch_buttons? integer[]  input actions to show as on-screen touch buttons, e.g. `{ input.LEFT, input.BTN1 }` (default: none). Any of `input.LEFT` … `input.SELECT`: a d-pad bottom-left (or a stick, see `touch_stick`), the BTN1–4 face diamond bottom-right (BTN1 south, BTN2 east, BTN3 north, BTN4 west), L1/R1 in the top corners with L2/R2 just inside them, and SELECT left of the pause button, pressing actions like a gamepad. They show from the first frame on Android and in a browser whose main pointer is a finger, and in other browsers from the first touch. A finger that lands on a button is absent from `input.touch` and the mouse. An image named `touch_<ACTION>` (e.g. `touch_BTN1`) replaces that button's default look, stretched to fit. With the pause menu on, a pause button sits top-centre and opens it like Esc (skin: `touch_PAUSE`); the overlay d-pad and BTN1/BTN2 navigate the menu, and without a d-pad the player taps its rows. Missing or empty = no overlay
---@field touch_stick? boolean|"left"|"right"|"both"  analog sticks on the touch overlay: "left", "right" (or true) or "both" (default false). "left" = one for moving: it feeds `input.stick(1)`, holds LEFT, RIGHT, UP and DOWN as a gamepad's left stick does, and takes the d-pad's place, so directions in `touch_buttons` get no button. "right", or true = one for aiming: it feeds `input.stick(2)`. "both" = both. A finger landing in a stick's half of the screen, off every button, becomes its centre, and its drag reads through the pad's radial deadzone, full tilt about an eighth of the short side away. While held, it wins over any other source. One finger per stick; it's absent from `input.touch` and the mouse and presses no button. The sticks rest, and don't start, while the pause menu is open. Skins: `touch_STICK` (base) and `touch_KNOB`; the left one also shows faintly at rest. With a stick, the overlay and its pause button appear even without `touch_buttons`
---@field android_version_code? integer  Android only: the APK's version code, which must go up with every release (default 1). A whole number from 1 to 2100000000; Android installs a higher one as an update
---@field android_version_name? string  Android only: the version players see, e.g. "1.2.0" (default "1.0")
---@field lua_vm? "lua55"|"luajit"  the Lua VM the game runs on, "lua55" or "luajit" (default "lua55"). "lua55" = Lua 5.5 everywhere; "luajit" = LuaJIT on Linux x64 and Windows x64 (`nekomata run`/`dev` hand the game to the `nekomata-jit` next to them), Lua 5.5 everywhere else, so the game must run on both
---@field export_exclude? string[]  files and folders `nekomata export` leaves out, e.g. `{ "tests", "tests.lua" }` (default: none). Paths from the project's folder with `/` separators, a folder with everything under it. No wildcards. Development still sees them
---@field orientation? "landscape"|"portrait"|"sensor"  Android only: how the screen turns, "landscape", "portrait" or "sensor" (default "landscape"). "landscape" = either landscape direction, "portrait" = upright portrait, "sensor" = whichever way the phone is held. The app always runs full-screen, with the status and navigation bars hidden

---The key of each action, such as `"K"`, `"Left"` or `"Space"`.
---@class Nekomata.DefaultKeys
---@field LEFT? Nekomata.Key
---@field RIGHT? Nekomata.Key
---@field UP? Nekomata.Key
---@field DOWN? Nekomata.Key
---@field BTN1? Nekomata.Key
---@field BTN2? Nekomata.Key
---@field BTN3? Nekomata.Key
---@field BTN4? Nekomata.Key
---@field L1? Nekomata.Key
---@field L2? Nekomata.Key
---@field R1? Nekomata.Key
---@field R2? Nekomata.Key
---@field SELECT? Nekomata.Key

---The gamepad button of each action, such as `"FaceDown"`, `"DpadLeft"` or `"L1"`.
---@class Nekomata.DefaultPad
---@field LEFT? Nekomata.PadButton
---@field RIGHT? Nekomata.PadButton
---@field UP? Nekomata.PadButton
---@field DOWN? Nekomata.PadButton
---@field BTN1? Nekomata.PadButton
---@field BTN2? Nekomata.PadButton
---@field BTN3? Nekomata.PadButton
---@field BTN4? Nekomata.PadButton
---@field L1? Nekomata.PadButton
---@field L2? Nekomata.PadButton
---@field R1? Nekomata.PadButton
---@field R2? Nekomata.PadButton
---@field SELECT? Nekomata.PadButton

---The name of each action in the pause menu.
---@class Nekomata.ActionNames
---@field LEFT? string
---@field RIGHT? string
---@field UP? string
---@field DOWN? string
---@field BTN1? string
---@field BTN2? string
---@field BTN3? string
---@field BTN4? string
---@field L1? string
---@field L2? string
---@field R1? string
---@field R2? string
---@field SELECT? string

---A key `_config().default_keys` can name: every key a player can bind.
---@alias Nekomata.Key "A"|"B"|"C"|"D"|"E"|"F"|"G"|"H"|"I"|"J"|"K"|"L"|"M"|"N"|"O"|"P"|"Q"|"R"|"S"|"T"|"U"|"V"|"W"|"X"|"Y"|"Z"|"0"|"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"Left"|"Right"|"Up"|"Down"|"Space"|"Tab"|"Period"|"Comma"|"Slash"|"Apostrophe"|"Semicolon"|"Minus"|"Equal"|"LeftBracket"|"RightBracket"|"Backslash"|"Backtick"|"Insert"|"Home"|"End"|"PageUp"|"PageDown"

---A gamepad button `_config().default_pad` can name, by its place on the pad: every button a player can bind.
---@alias Nekomata.PadButton "DpadLeft"|"DpadRight"|"DpadUp"|"DpadDown"|"FaceDown"|"FaceRight"|"FaceUp"|"FaceLeft"|"L1"|"L2"|"R1"|"R2"|"Select"

-- ## Graphics: colors

---The palette's 16 colors, `1` to `16`: PICO-8's, unless `palette.png`
---changes them. The numbers match `gfx.spr` and Lua array convention. Slot
---`0` is `COLOR_TRUE_WHITE` (pure white regardless of palette); any index
---above the active palette's length renders as a magenta sentinel.
---@class Nekomata.Gfx
---@field COLOR_TRUE_WHITE   integer  pure white (255, 255, 255), not in the palette: the tint that changes nothing (`0`)
---@field COLOR_BLACK        integer  1
---@field COLOR_DARK_BLUE    integer  2
---@field COLOR_DARK_PURPLE  integer  3
---@field COLOR_DARK_GREEN   integer  4
---@field COLOR_BROWN        integer  5
---@field COLOR_DARK_GRAY    integer  6
---@field COLOR_LIGHT_GRAY   integer  7
---@field COLOR_WHITE        integer  8
---@field COLOR_RED          integer  9
---@field COLOR_ORANGE       integer  10
---@field COLOR_YELLOW       integer  11
---@field COLOR_GREEN        integer  12
---@field COLOR_BLUE         integer  13
---@field COLOR_INDIGO       integer  14
---@field COLOR_PINK         integer  15
---@field COLOR_PEACH        integer  16
gfx = {}

-- ## Graphics: screen

---Fills the whole screen with a color, whatever the Camera (`gfx.camera`).
---@param color integer  a gfx.COLOR_* constant
function gfx.clear(color) end

-- ## Graphics: camera

---Shifts drawing by a world position, for this `_draw` only; no arguments =
---back to the origin. That position is the Camera, drawn at the screen's
---top-left. Every drawing call after it in this `_draw` is shifted by it, so
---a world wider than the screen scrolls without changing any draw call.
---
---The Camera is back at `0, 0` at the start of every `_draw`, so call it
---each frame. Call `gfx.camera()` with no arguments to return to the
---origin mid-frame and draw a HUD over the scrolled world. Fractional
---positions are rounded to whole pixels, so keep sub-pixel smoothing in
---your own state; negative positions work.
---
---Only drawing moves: `gfx.clear` fills the whole screen, `gfx.get_px`
---reads unshifted screen pixels, and `input.mouse` and touch points stay
---unshifted. Add the Camera to the mouse position to find the world point
---under the cursor. Screen shake still works on top.
---
---Pass both `x` and `y`, or neither; anything else raises an error.
---```lua
---function _draw()
---  gfx.clear(gfx.COLOR_BLACK)
---  gfx.camera(State.cam.x, State.cam.y)
---  draw_world()
---  gfx.camera() -- HUD from here on
---  gfx.text("score " .. State.score, 2, 2, gfx.COLOR_WHITE)
---end
---```
---@param x? number  world x drawn at the left edge, in game-space pixels
---@param y? number  world y drawn at the top edge, in game-space pixels
---@return integer prev_x  the previous whole-pixel Camera x
---@return integer prev_y  the previous whole-pixel Camera y
function gfx.camera(x, y) end

-- ## Graphics: shapes

---Draws a single pixel.
---@param x     number  x in game-space pixels
---@param y     number  y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.px(x, y, color, alpha) end

---Draws a line from (x1, y1) to (x2, y2).
---@param x1    number  start x in game-space pixels
---@param y1    number  start y in game-space pixels
---@param x2    number  end x in game-space pixels
---@param y2    number  end y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.line(x1, y1, x2, y2, color, alpha) end

---Draws a line with a thickness.
---@param x1        number   start x in game-space pixels
---@param y1        number   start y in game-space pixels
---@param x2        number   end x in game-space pixels
---@param y2        number   end y in game-space pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha) end

---Draws a rectangle outline.
---@param x     number  left edge in game-space pixels
---@param y     number  top edge in game-space pixels
---@param w     number  width in pixels
---@param h     number  height in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect(x, y, w, h, color, alpha) end

---Draws a filled rectangle.
---@param x     number  left edge in game-space pixels
---@param y     number  top edge in game-space pixels
---@param w     number  width in pixels
---@param h     number  height in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect_fill(x, y, w, h, color, alpha) end

---Draws a rectangle outline with a thickness.
---@param x         number   left edge in game-space pixels
---@param y         number   top edge in game-space pixels
---@param w         number   width in pixels
---@param h         number   height in pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect_ex(x, y, w, h, thickness, color, alpha) end

---Draws a circle outline centered at (x, y).
---@param x     number  center x in game-space pixels
---@param y     number  center y in game-space pixels
---@param r     number  radius in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ(x, y, r, color, alpha) end

---Draws a filled circle centered at (x, y).
---@param x     number  center x in game-space pixels
---@param y     number  center y in game-space pixels
---@param r     number  radius in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ_fill(x, y, r, color, alpha) end

---Draws a circle outline with a thickness. Stroke is centered on the nominal
---radius so concentric `circ_ex` calls at radii `r`, `r-1`, `r-2`, ... draw
---flush rings with no gaps.
---@param x         number   center x in game-space pixels
---@param y         number   center y in game-space pixels
---@param r         number   radius in pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ_ex(x, y, r, thickness, color, alpha) end

---Draws a triangle outline from three points.
---@param x1    number   first vertex x in game-space pixels
---@param y1    number   first vertex y in game-space pixels
---@param x2    number   second vertex x in game-space pixels
---@param y2    number   second vertex y in game-space pixels
---@param x3    number   third vertex x in game-space pixels
---@param y3    number   third vertex y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha) end

---Draws a filled triangle from three points. Vertex order doesn't
---matter; winding is corrected internally.
---@param x1    number   first vertex x in game-space pixels
---@param y1    number   first vertex y in game-space pixels
---@param x2    number   second vertex x in game-space pixels
---@param y2    number   second vertex y in game-space pixels
---@param x3    number   third vertex x in game-space pixels
---@param y3    number   third vertex y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha) end

-- ## Graphics: text

---Draws text at (x, y) in the given color. Uses the bundled monogram
---font (a 5×7 pixel font with 12px line height), or the project's `font.png`.
---`text` can be any value: numbers, booleans and nil render as `tostring`
---would, so debug values need no conversion.
---@param text  any     value to render
---@param x     number  left edge in game-space pixels
---@param y     number  top edge in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.text(text, x, y, color, alpha) end

---Draws text with a scale, a rotation, an alpha and letter spacing. Rotation
---pivots around the center of the text's unrotated, spaced bounding box; (x,
---y) stays the top-left at `rotation = 0`. Integer scale values render crisp
---(monogram is a bitmap font with POINT filter); fractional values blur, so
---use integers unless you specifically want a smooth tween.
---@param text     any      value to render (any type, as in `gfx.text`)
---@param x        number   left edge in game-space pixels (unrotated bounding box)
---@param y        number   top edge in game-space pixels (unrotated bounding box)
---@param scale    number   font-size multiplier; integer recommended for crisp text
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param color    integer  a gfx.COLOR_* constant
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
---@param spacing  number   letter spacing in font pixels, added after each glyph and multiplied by `scale`; `0` for none, negative tightens. Integers stay crisp
function gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing) end

-- ## Graphics: sprites

---Draws a sprite of `sprites.png` at (x, y), by its index. A sprite is
---16×16, unless `_config().sprite_size` says otherwise. The sheet is
---`sprites.png` next to the game's main .lua; indices run left-to-right,
---top-to-bottom. Alpha-channel pixels render as transparent.
---@param index integer  one-based sprite index (1 = top-left cell)
---@param x     number   destination left edge in game-space pixels
---@param y     number   destination top edge in game-space pixels
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.spr(index, x, y, alpha) end

---Draws a sprite with flips, a rotation, a tint and an alpha, all required.
---Rotation pivots around the center of the sprite; (x, y) stays the top-left
---of the unrotated bounding box.
---@param index    integer  one-based sprite index (1 = top-left cell)
---@param x        number   destination left edge in game-space pixels
---@param y        number   destination top edge in game-space pixels
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the sprite; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha) end

---Draws one sprite at every point of `positions`, `{x1, y1, x2, y2, ...}`.
---The points are top-left corners in game-space pixels, rounded as `gfx.spr`
---rounds them. One call instead of one `gfx.spr` per copy. An empty table
---draws nothing; an odd number of values, or a value that isn't a number,
---raises an error.
---@param index     integer   one-based sprite index (1 = top-left cell); out of range draws nothing
---@param positions number[]  flat list of x, y pairs
function gfx.spr_batch(index, positions) end

---`gfx.spr_batch` with the flips, rotation, tint and alpha of `gfx.spr_ex`.
---Every copy in the call shares them. Each copy rotates around its own
---centre; each point is the top-left of its unrotated bounding box. All
---seven args required.
---@param index     integer   one-based sprite index (1 = top-left cell); out of range draws nothing
---@param positions number[]  flat list of x, y pairs, as in `gfx.spr_batch`
---@param flip_x    boolean   flip horizontally (mirror left/right) when true
---@param flip_y    boolean   flip vertically (mirror top/bottom) when true
---@param rotation  number    rotation in radians; `0` for none
---@param tint      integer   palette color to multiply over the sprite; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha     number    opacity in `0..1`; `1.0` is opaque
function gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha) end

---Draws the rectangle (sx, sy, sw, sh) of `sprites.png` at (dx, dy), at its
---own size. `s*` args index into the source sheet in pixels; `d*` args are
---the destination on screen.
---@param sx number  source rect left edge on `sprites.png` (pixels)
---@param sy number  source rect top edge on `sprites.png` (pixels)
---@param sw number  source rect width in pixels
---@param sh number  source rect height in pixels
---@param dx number  destination left edge in game-space pixels
---@param dy number  destination top edge in game-space pixels
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.sspr(sx, sy, sw, sh, dx, dy, alpha) end

---Draws a rectangle of `sprites.png` stretched to (dw, dh), with flips,
---rotation, tint and alpha. Rotation pivots around the center of the
---destination rect; (dx, dy) stays the top-left of the unrotated bounding
---box. All thirteen args required; write a thin wrapper if a particular flag
---combination shows up often in your code.
---@param sx       number   source rect left edge on `sprites.png` (pixels)
---@param sy       number   source rect top edge on `sprites.png` (pixels)
---@param sw       number   source rect width in pixels
---@param sh       number   source rect height in pixels
---@param dx       number   destination left edge in game-space pixels
---@param dy       number   destination top edge in game-space pixels
---@param dw       number   destination width in pixels (stretches the source)
---@param dh       number   destination height in pixels (stretches the source)
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the sprite; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) end

-- ## Graphics: images

---Draws the image `images/<name>.png` with its top-left at (x, y). It is
---drawn whole, at its native size. `images/title.png` is the image
---`"title"`. Drawing a missing image does nothing, like `gfx.spr` with a bad
---index.
---@param name   string  image name: the file name in `images/` without `.png`
---@param x      number  destination left edge in game-space pixels
---@param y      number  destination top edge in game-space pixels
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.img(name, x, y, alpha) end

---Draws an image with flips, a rotation, a tint and an alpha, all required.
---Rotation pivots around the center of the image; (x, y) stays the top-left
---of the unrotated bounding box.
---@param name     string   image name: the file name in `images/` without `.png`
---@param x        number   destination left edge in game-space pixels
---@param y        number   destination top edge in game-space pixels
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the image; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha) end

---Draws a rectangle of an image at (dx, dy), at its own size. The image
---counterpart of `gfx.sspr`.
---@param name   string  image name: the file name in `images/` without `.png`
---@param sx     number  source rect left edge on the image (pixels)
---@param sy     number  source rect top edge on the image (pixels)
---@param sw     number  source rect width in pixels
---@param sh     number  source rect height in pixels
---@param dx     number  destination left edge in game-space pixels
---@param dy     number  destination top edge in game-space pixels
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha) end

---Draws a rectangle of an image stretched to (dw, dh), with flips, rotation,
---tint and alpha. All of them are required. Rotation pivots around the
---center of the destination rect. The image counterpart of `gfx.sspr_ex`.
---@param name     string   image name: the file name in `images/` without `.png`
---@param sx       number   source rect left edge on the image (pixels)
---@param sy       number   source rect top edge on the image (pixels)
---@param sw       number   source rect width in pixels
---@param sh       number   source rect height in pixels
---@param dx       number   destination left edge in game-space pixels
---@param dy       number   destination top edge in game-space pixels
---@param dw       number   destination width in pixels (stretches the source)
---@param dh       number   destination height in pixels (stretches the source)
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the image; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) end

---An image's width and height in pixels, or `nil, nil` when there's no such
---image.
---@param name string  image name: the file name in `images/` without `.png`
---@return integer? w
---@return integer? h
function gfx.img_size(name) end

---True when `images/<name>.png` exists.
---@param name string  image name: the file name in `images/` without `.png`
---@return boolean
function gfx.has_img(name) end

-- ## Graphics: reading pixels

---Reads a pixel of a sprite: red, green, blue and palette index. `index`
---selects a sprite cell (1-based, same shape as `gfx.spr`); `(x, y)` is the
---offset inside the cell, with `(0, 0)` as that cell's top-left. Returns RGB
---plus the 1-based palette slot for exact RGB matches; returns four `nil`s
---for an out-of-range index, out-of-cell coordinates, a project with no
---`sprites.png`, or a fully transparent pixel (`gfx.spr` draws alpha-keyed,
---so a transparent pixel reads as "nothing here" rather than as its backing
---RGB).
---
---Unlike `gfx.get_px`, sprite reads are deterministic and unaffected
---by draw order: handy for pixel-perfect sprite collision and for
---data-baked levels where you paint the layout into the sheet and
---read it back at startup to spawn entities.
---@param index integer  one-based sprite index (1 = top-left cell)
---@param x     number   0-based x inside the cell, in pixels
---@param y     number   0-based y inside the cell, in pixels
---@return integer? r              red channel, 0..255
---@return integer? g              green channel, 0..255
---@return integer? b              blue channel, 0..255
---@return integer? palette_index  1-based palette slot, or nil if off-palette
function gfx.get_spr_px(index, x, y) end

---Reads a screen pixel of the last frame: red, green, blue and palette
---index; expensive on web. Returns the RGB channels of the color at `(x, y)`
---plus the 1-based palette slot when the color is an exact match for an
---active palette entry (e.g. anything drawn with a `gfx.COLOR_*` constant).
---Returns four `nil`s for off-screen coordinates, on the very first frame
---before any drawing has happened, and for a game's first-ever call when it
---comes from `_draw` (capture starts on first use).
---
---Reads reflect the previous frame's finished image, so in-progress
---draws inside the current `_draw` aren't visible. Common uses:
---collision-by-color, fog-of-war reveals, water reflections, palette
---swap effects.
---
---`x, y` are unshifted screen pixels, like `input.mouse()`: the Camera
---(`gfx.camera`) doesn't move them.
---
---PERFORMANCE: expensive, especially on web. Once a game calls this,
---the engine copies every frame back from the GPU. If you only need
---to sample your own sprite art, use `gfx.get_spr_px`, which is cheap.
---@param x number  x in game-space pixels (0 = left edge)
---@param y number  y in game-space pixels (0 = top edge)
---@return integer? r              red channel, 0..255
---@return integer? g              green channel, 0..255
---@return integer? b              blue channel, 0..255
---@return integer? palette_index  1-based palette slot, or nil if off-palette
function gfx.get_px(x, y) end

-- ## Graphics: 3D

---A rectangle of the sprite sheet or an image, in whole pixels.
---@class Nekomata.TriBatchRect
---@field x number  left edge
---@field y number  top edge
---@field w number  width, 1 or more
---@field h number  height, 1 or more

---Fades what is far away into a color.
---@class Nekomata.TriBatchFog
---@field color integer  palette color that things fade into
---@field from  number   distance where the fog starts, 0 or more
---@field to    number   distance from which only the fog's color is left; more than `from`

---The texture (`sheet` or `image`, not both) and the look of the whole batch.
---@class Nekomata.TriBatchOptions
---@field sheet? boolean  `true` takes the texture from `sprites.png`
---@field image? string   takes the texture from this image, `images/<name>.png`; a missing one draws nothing
---@field rect?  Nekomata.TriBatchRect  the part of the sheet or image that is the texture, such as one cell; `u, v` count from its corner. One that leaves the picture draws nothing
---@field alpha? number   opacity in `0..1`, opaque by default; below 1 the batch hides nothing, so draw it after the solid ones
---@field fog?   Nekomata.TriBatchFog  fades into a color with distance

---Draws 3D triangles, each `x, y, distance, u, v` for three corners, then a
---color. They are flat or textured, with correct perspective, each hiding
---what is farther away. The game does the 3D maths and passes where each
---corner lands on screen.
---
---`triangles` is one flat table with 16 numbers per triangle:
---`x, y, distance, u, v` for each of its three corners, then a palette
---color. `x, y` are game-space pixels, not rounded; `distance` is how far
---the corner is from the viewer, above 0, and whatever is nearer than 1
---is cut away; `u, v` are pixels of the texture, which repeats past its
---edges, and are unused without one. The color fills a flat triangle and tints a textured one:
---`gfx.COLOR_TRUE_WHITE` for no tint. Corners go in any order, and both
---sides are drawn.
---
---Fully transparent pixels draw nothing and hide nothing. All the
---batches of a `_draw` hide each other; 2D drawing covers what was drawn
---before it. An empty table draws nothing; a wrong number of values, one
---that isn't a number, a distance that isn't above 0, or a wrong or
---incomplete option raises an error.
---@param triangles number[]             16 numbers per triangle; reuse one table across frames
---@param options?  Nekomata.TriBatchOptions  the texture (`sheet` or `image`, not both; flat triangles without one), and the `rect`, `alpha` and `fog` of the whole batch
function gfx.tri_batch(triangles, options) end

-- ## Graphics: shaders

---Runs the shader `shaders/<name>.fs` over the whole picture; `nil` = none.
---Loads `shaders/<name>.fs` (and optional `<name>.vs`) and runs it as the
---final pass when the game render target is blitted to the window. On GLES
---targets (web, Android, Linux ARM) the loader prefers `<name>_es.fs` (GLSL
---ES 100); on desktop GL it prefers `<name>.fs` (GLSL 330). Shader source
---live-reloads on save in `nekomata dev`.
---@param name string|nil  shader name (file stem under `shaders/`), or nil to clear
function gfx.shader_set(name) end

---Sets a uniform of the active shader: a number, or a table of 2 to 4
---numbers. The value type drives the uniform type: a number maps to float, a
---2/3/4-length numeric table maps to vec2 / vec3 / vec4. Queues the write;
---the engine flushes queued uniforms once per frame before the post-process
---pass.
---@param name  string                                    uniform name as declared in the shader source
---@param value number|number[]                           float, or {x, y} / {x, y, z} / {x, y, z, w}
function gfx.shader_uniform(name, value) end

-- ## Effects

---Effects for the whole screen, the "juice": hitstop, screen shake, flash
---and slow motion. Each call sets per-session state that decays once per
---frame. Stacking rule across all four: longer duration wins; for the
---magnitude param, the latest call wins. Spam-calling is safe.
effect = {}

---Freezes `_update` for `time` seconds; `_draw` goes on. `_draw` keeps
---running so the world stays on-screen. The classic juice trick for weighty
---hits: pair with `effect.screen_shake` and `effect.flash` on impact. If a
---longer hitstop is already in flight, this call is a no-op (longer wins).
---@param time number  seconds to freeze update
function effect.hitstop(time) end

---Shakes the picture for `time` seconds, by up to `intensity` game pixels.
---Magnitude decays linearly to zero across the duration. The shake is
---applied to the RT-to-screen blit, so overlays drawn outside the world
---(error, REC indicator) stay stable.
---@param time      number  seconds to shake
---@param intensity number  maximum offset in game pixels (try 2-6)
function effect.screen_shake(time, intensity) end

---Covers the picture with a color that fades out over `time` seconds. Alpha
---decays linearly from opaque to transparent. White on hits, red on damage,
---etc.
---@param time  number   seconds the flash is visible
---@param color integer  a gfx.COLOR_* constant
function effect.flash(time, color) end

---Multiplies the `dt` that `_update` gets by `scale`, for `time` seconds.
---`scale=0.5` is half-speed; `scale=0` freezes update (use `effect.hitstop`
---for that explicitly); `scale>1` plays faster. Wall-clock decay is
---unaffected; the slow_mo timer itself counts down at real time.
---@param time  number  seconds the scale is applied
---@param scale number  dt multiplier; 0..1 for slow, >1 for fast
function effect.slow_mo(time, scale) end

---Stops all running effects at once (hitstop, screen_shake, flash, slow_mo).
---Useful on game-over, scene transitions, or anywhere lingering juice would
---clash with the new state. Reset and F5 / Ctrl+R already call this
---internally; this is the manual escape hatch.
function effect.stop() end

-- ## Animation: frames and events

---Animation playback mode: `"loop"` wraps forever; `"once"` plays one
---pass and holds its last animation frame.
---@alias Nekomata.AnimationMode "loop"|"once"

---One step of an animation: a sprite index held for `ms` milliseconds.
---@class Nekomata.AnimationFrame
---@field spr integer  1-based sprite index, as `gfx.spr` takes
---@field ms integer  how long the frame shows, in milliseconds (at least 1)
---@field event? string  animation event fired as the frame starts

---An animation: an ordered list of animation frames and how it plays
---past its last one. Animation files under `animations/` return a table
---of these by name.
---@class Nekomata.Animation
---@field mode Nekomata.AnimationMode  `"loop"` starts over, `"once"` holds its last frame
---@field frames Nekomata.AnimationFrame[]  the sprites to show, in order

---Plays animations without keeping state: what shows depends only on the
---time. So many sprites can share one animation, each offset by its own
---phase. Drive `t` from a clock summed from `dt`, not `neko.elapsed`, so
---animations respect slow-mo, hitstop and the pause menu.
---@class Nekomata.Anim
anim = {}

---The sprite index showing at `t` seconds. A `"loop"` animation wraps,
---negative `t` included; a `"once"` animation holds its last frame from its
---end onward. Returns nil for an animation with no frames.
---@param a Nekomata.Animation
---@param t number  seconds since the animation started
---@return integer? spr
function anim.frame(a, t) end

---The animation events of the frames that start in `[t0, t1)` seconds, in
---time order. A `"loop"` animation reports every cycle the range spans; a
---`"once"` animation only its first pass. An empty or backward range returns
---`{}`. Passing consecutive ranges (`t_prev, t`) reports each event exactly
---once. An animation with no events returns `{}` over any range. Raises an
---error if the range spans more than 10000 cycles of a `"loop"` animation
---with events (a 1 ms cycle still allows a 10 s range).
---@param a Nekomata.Animation
---@param t0 number  range start, seconds (inclusive)
---@param t1 number  range end, seconds (exclusive)
---@return string[] events
function anim.events(a, t0, t1) end

-- ## Animation: players

---Plays one animation at a time, on its own clock. `set` has the animations
---by name, and the clock advances by the `dt` you give `update`. Keep it in
---`State`: it holds only plain fields and looks the animation up by name on
---every call, so it survives live reload and a re-saved animation file takes
---effect without F5.
---@class Nekomata.AnimationPlayer
---@field name string?  the animation playing, nil before the first `play`
---@field t number  seconds since the animation started
---@field speed number  clock multiplier (default 1); 0 freezes, 2 doubles
local AnimationPlayer = {}

---Returns an animation player for `set`, a table of animations by name. That
---is usually an animation file: `anim.player(require("animations.hero"))`.
---Nothing plays until the first `play`.
---@param set table<string, Nekomata.Animation>
---@return Nekomata.AnimationPlayer
function anim.player(set) end

---Plays an animation of the set; does nothing if it's already playing,
---unless `restart`. A new name or a restart starts from its first frame, and
---the next `update` reports that frame's animation event. Raises an error
---naming `name` and listing the animations that exist if `set` has no such
---animation.
---@param name string
---@param restart? boolean
function AnimationPlayer:play(name, restart) end

---Advances by `dt * speed` seconds and returns the animation events crossed,
---in time order. Pass the game's `dt`, so slow-mo, hitstop and the pause
---menu slow or stop the animation too. Raises the `anim.events` error if one
---update spans more than 10000 cycles of a `"loop"` animation with events.
---@param dt number  seconds
---@return string[] events
function AnimationPlayer:update(dt) end

---The sprite index showing now, or nil before the first `play`.
---@return integer? spr
function AnimationPlayer:spr() end

---True once a `"once"` animation has ended; with `name`, only if it's that
---one. It then holds its last frame. Always false for a `"loop"` animation.
---Given `name`, true only when `name` is the current animation, so
---`p:done("attack")` is `p.name == "attack" and p:done()`. Raises the `play`
---error if `set` has no animation `name`.
---@param name? string
---@return boolean
function AnimationPlayer:done(name) end

---True from a `play` until a `"once"` animation ends; with `name`, only if
---it's that one. A `"loop"` animation plays on, and `speed = 0` does not end
---it. False before the first `play`. Given `name`, true only when `name` is
---the current animation, so `not p:playing("attack")` holds input until an
---attack ends. Raises the `play` error if `set` has no animation `name`.
---@param name? string
---@return boolean
function AnimationPlayer:playing(name) end

-- ## Music files

---@class Nekomata.Music
music = {}

---Plays the track `music/<name>` once. Names are file stems from the
---`music/` directory next to the game's main .lua (e.g. `music/intro.ogg` →
---"intro"). Recognized extensions: ogg, mp3, wav, flac. Stops the
---currently-playing track first if there is one. Unknown names silently
---no-op. Callable from `_init` so a title track can start the moment the
---window opens.
---@param name string  file stem under `music/`
function music.play(name) end

---Plays the track `music/<name>` over and over. Stops the currently-playing
---track first. Callable from `_init`.
---@param name string  file stem under `music/`
function music.loop(name) end

---Stops the music. No-op when nothing is.
function music.stop() end

---Plays a track with a volume, a pitch, a pan, and looping or not. Replaces
---the simple `play` and `loop` for cases that need configuration; subsequent
---`music.mutate` calls modulate from these initial values.
---@param name    string   file stem under `music/`
---@param volume  number   `0..1` multiplier on the pause-menu music volume; `1.0` = identity
---@param pitch   number   pitch multiplier; `1.0` = identity
---@param pan     number   stereo pan; `-1` left, `0` center, `1` right
---@param looping boolean  `true` plays in a loop, `false` plays once
function music.play_ex(name, volume, pitch, pan, looping) end

---Changes the volume, pitch and pan of the music that is playing. Replace
---semantics — each call sets the absolute current values. No-op when nothing
---is playing. Common uses: ducking volume during dialogue, pitch-warping
---during hitstun, fading on death. Track the params in your own game state
---if you want tweens; the engine doesn't expose getters by design.
---@param volume number  `0..1` multiplier on the pause-menu music volume
---@param pitch  number  pitch multiplier; `1.0` = identity
---@param pan    number  stereo pan; `-1` left, `0` center, `1` right
function music.mutate(volume, pitch, pan) end

-- ## Synth: play and stop

---Generated sounds, and `.wav` files as samples, mixed on the audio thread.
---That makes them low-latency and immune to frame stalls. A voice can fire a
---one-shot effect or sustain like a music tone. A sound effect from a `.wav`
---file is an instrument with a sample part (`{ sample = "jump" }` plays
---`sfx/jump.wav`). Start a voice with `synth.sfx(opts)` (rides the
---pause-menu SFX slider) or `synth.music(opts)` (rides the MUSIC slider) so
---a player's volume sliders attenuate the right sounds; both take the same
---`opts` and return a voice id.
---
---Every part plays a model (below). The waveform constants of before
---instruments (`synth.SINE`, `SAW`, `SQUARE`, `NOISE`, `TRIANGLE`) are
---gone: reading one is an error that says how to migrate (`nekomata
---migrate`, and manual/migrating.md, "Migrating from patches").
---
---Envelope (amplitude) shapes:
---
---- AHD:  Attack→Hold→Decay to zero; a *timed* one-shot (self-terminating)
---- ADSR: Attack→Decay→Sustain (held) →Release; sustains until `synth.stop`
---- DRUM: punchy percussive one-shot (fast attack, curved decay)
---
---Modulator destinations, for a `mods` entry's `dest`: the part parameter
---the modulator moves, by up to its `amount`:
---
---- LEVEL:     the level, scaled by `1 - amount + amount * envelope`
---  (amount `0..1`); several multiply
---- PITCH:     the pitch, by `amount` semitones
---- HARMONICS, TIMBRE, MORPH: the model control, by `amount` (`-1..1`)
---- CUTOFF, RESONANCE, AUX: the tone control, by `amount` (`-1..1`)
---- DEGRADE:   the part's `degrade`, by `amount` (`-1..1`)
---- START, LOOP_START, LENGTH: a sample part's control, by `amount` (`-1..1`)
---- PAN:       the part's pan, by `amount` (`-1..1`) from where the
---  instrument, the part and `synth.set_pan` place it; several add
---
---LFO shapes, for a `mods` entry's `lfo`. Each starts its cycle at the
---note-on and swings the destination by up to `amount` either way (aimed
---at LEVEL, it dips the level from full by up to `amount`):
---
---- LFO_TRIANGLE:  up, down past the note, back
---- LFO_SINE:      as the triangle, smooth
---- LFO_RAMP_UP:   rises over the cycle, then jumps back
---- LFO_RAMP_DOWN: falls over the cycle, then jumps back
---- LFO_SQUARE:    up for half the cycle, down for the other half
---
---Beat divisions, for an LFO's `sync`: how long its cycle lasts, as a note
---value in 4/4 at the tempo it plays at (a song's `bpm`, or 120 bpm for
---`synth.sfx` and `synth.music`, which have no song clock). `SYNC_1_4`
---is one beat; a `T` is a triplet:
---
---- SYNC_4_1, SYNC_2_1, SYNC_1_1: four bars, two bars, one bar
---- SYNC_1_2, SYNC_1_4, SYNC_1_8, SYNC_1_16, SYNC_1_32
---- SYNC_1_4T, SYNC_1_8T, SYNC_1_16T
---
---Models, for a part's `model` (default VA): each is a synthesis method
---from Mutable Instruments Plaits, shaped by `harmonics`, `timbre` and
---`morph` (each `0..1`):
---
---- VA: virtual analog, two classic oscillators. `harmonics` detunes the
---  second one (unison at `0.5`, up to fifths and octaves either side),
---  `timbre` widens and then hard-syncs a square mixed in, `morph` takes
---  the second one from a triangle through notched saws, fading it out
---  toward `1`
---- WAVESHAPING: a triangle bent by a waveshaper, then folded. `harmonics`
---  picks the waveshaper's curve, `timbre` folds harder, `morph` skews the
---  triangle toward a ramp
---- FM2: two-operator FM, a sine bending another sine's phase. `harmonics`
---  sets the frequency ratio (it settles on musical ones), `timbre` the
---  depth, `morph` feedback (rougher below `0.5`, noisier above)
---- FORMANT: short sine bursts restarted every cycle, like a vowel or a
---  resonant filter. `timbre` sets the formant, `harmonics` a second
---  formant's ratio, `morph` the bursts' shape
---- ADDITIVE: 24 sine harmonics around a peak. `timbre` moves the peak up
---  the series, `morph` narrows it, `harmonics` adds ripples
---- WAVETABLE: a grid of single-cycle waves. `timbre` and `morph` pick a
---  column and a row, `harmonics` a bank (its top half snaps between waves)
---- CHORDS: a four-note chord. `harmonics` picks the chord, `timbre` its
---  inversion, `morph` the sound, from organ to strings to wavetables
---- SPEECH: vowels. `harmonics` moves from filter formants to 8-bit SAM to
---  LPC (which starts each note on a consonant), `morph` picks the vowel,
---  `timbre` shifts the formants. Given `words`, it speaks one instead:
---  `harmonics` picks the word, `morph` how much of its recorded intonation
---  plays (`freq = 100` is the pitch it was recorded at); it shapes its own
---  loudness
---- SWARM: eight sawtooth voices in short grains around the note.
---  `harmonics` scatters their pitches (unison at `0`), `timbre` sets how
---  often grains start, `morph` goes from short separate blips to long
---  overlapping glides. Aux plays sines instead of saws
---- FILTERED_NOISE: noise through a resonant filter tuned to the note.
---  `harmonics` sweeps the filter from low-pass through band-pass to
---  high-pass, `timbre` takes the noise from slow random steps to hiss,
---  `morph` adds resonance until it whistles. Aux is two band-passes,
---  the second up to two octaves off, set by `harmonics`
---- PARTICLE: random clicks ringing resonant filters near the note.
---  `harmonics` scatters the filters' pitches, `timbre` sets how dense the
---  clicks are, `morph` smears them into a wash below `0.5` and makes the
---  filters ring above it. Aux is the bare clicks
---- STRING: a plucked string, struck on every note-on. `harmonics` goes
---  from a buzzing bridge through a plain string to a stiff, bell-like
---  one, `timbre` brightens the pluck, `morph` lengthens the decay (rings
---  on near `1`). Aux is the noise burst that plucks it
---- MODAL: a struck bar, plate or bell, struck on every note-on.
---  `harmonics` stretches its partials from bar to bell, `timbre`
---  brightens the strike, `morph` lengthens the decay. Aux is the strike
---- BASS_DRUM: an 808-style kick, struck on every note-on. `harmonics`
---  adds a pitch punch, then overdrive past `0.5`; `timbre` brightens it,
---  `morph` lengthens the decay. Aux is a 909-style kick
---- SNARE: an 808-style snare, struck on every note-on. `harmonics` mixes
---  from drum body to snare noise, `timbre` brightens the body, `morph`
---  lengthens the decay. Aux is a 909-style snare
---- HI_HAT: an 808-style hi-hat, struck on every note-on. `harmonics`
---  blends in plain noise, `timbre` brightens it, `morph` opens it from
---  closed to open. Aux is a ring-modulated, harder-cut variant
---- VA_VCF: virtual analog through a resonant low-pass filter. `timbre`
---  opens the filter; `harmonics` adds resonance away from `0.5`, with a
---  steeper slope below it; `morph` goes from saw (`0`) to square
---  (`0.5`), then to a thin pulse and back, a sub-octave mixing in near
---  either end. Aux is the filter's high-pass
---- PHASE_DISTORTION: a sine whose phase is bent by a second oscillator,
---  in the manner of Casio's CZ synths. `harmonics` tunes the bending
---  oscillator, `timbre` sets how far it bends (from a pure sine to a
---  bright, resonant sweep), `morph` skews its shape. Aux lets the bending
---  oscillator run free for a metallic, FM-like tone
---- WAVE_TERRAIN: a point circling over a landscape, its height read as
---  the sound. `harmonics` picks the landscape (five smooth ones, then
---  three built from wavetables), `timbre` the circle's size (from a soft
---  tone to a rich one), `morph` slides the circle sideways. Aux is a
---  brighter, folded reading
---- STRING_MACHINE: a 1970s string ensemble, a chord of organ-style voices
---  through a filter and a chorus. `harmonics` picks the chord, `morph`
---  the stops (saws, string-like, to squares, organ-like), `timbre` the
---  brightness, with the chorus deepening away from `0.5`. Main and aux
---  are the chorus's two channels
---- CHIPTUNE: a chord of hard-synced squares, the sound of a game
---  console's sound chip. `harmonics` picks the chord, `timbre` its
---  inversion, `morph` the squares' sync, from thin pulses through plain
---  squares to buzzy. Aux is a stepped-triangle bass an octave down
---- RIDE: a ride cymbal, struck on every note-on, nekomata's own model.
---  `harmonics` takes its wash from pure metal to noise, `timbre` from dark
---  to bright, `morph` from a short choke to a long ring. Aux is the wash
---  without the ping
---- SIX_OP: 6-op FM, a DX7 voice (`dx7`). `harmonics` is the note's velocity,
---  which the voice turns into operator levels as it was designed to;
---  `timbre` brightens (above `0.5`) or darkens it; `morph` lengthens
---  (below `0.5`) or shortens its envelopes. It shapes its own decay
---
---Filter types, for a model's `filter`:
---
---- LOWPASS:  keeps what is below `cutoff` (darker as it falls)
---- HIGHPASS: keeps what is above `cutoff` (thinner as it rises)
---- BANDPASS: keeps a band around `cutoff`, narrower with `resonance`
---- NOTCH:    drops a band around `cutoff`, narrower with `resonance`
---@class Nekomata.Synth
---@field AHD      integer  0
---@field ADSR     integer  1
---@field DRUM     integer  2
---@field FOREVER  number   math.huge: an envelope `hold` that never ends
---@field LEVEL     integer  0
---@field PITCH     integer  1
---@field HARMONICS integer  2
---@field TIMBRE    integer  3
---@field MORPH     integer  4
---@field CUTOFF    integer  5
---@field RESONANCE integer  6
---@field AUX       integer  7
---@field DEGRADE   integer  8
---@field START     integer  9
---@field LOOP_START integer 10
---@field LENGTH    integer  11
---@field PAN       integer  12
---@field LFO_TRIANGLE  integer  0
---@field LFO_SINE      integer  1
---@field LFO_RAMP_UP   integer  2
---@field LFO_RAMP_DOWN integer  3
---@field LFO_SQUARE    integer  4
---@field SYNC_4_1   integer  0
---@field SYNC_2_1   integer  1
---@field SYNC_1_1   integer  2
---@field SYNC_1_2   integer  3
---@field SYNC_1_4   integer  4
---@field SYNC_1_8   integer  5
---@field SYNC_1_16  integer  6
---@field SYNC_1_32  integer  7
---@field SYNC_1_4T  integer  8
---@field SYNC_1_8T  integer  9
---@field SYNC_1_16T integer  10
---@field VA       integer  0
---@field WAVESHAPING integer  1
---@field FM2      integer  2
---@field FORMANT  integer  3
---@field ADDITIVE integer  4
---@field WAVETABLE integer  5
---@field CHORDS   integer  6
---@field SPEECH   integer  7
---@field SWARM    integer  8
---@field FILTERED_NOISE integer  9
---@field PARTICLE integer  10
---@field STRING   integer  11
---@field MODAL    integer  12
---@field BASS_DRUM integer  13
---@field SNARE    integer  14
---@field HI_HAT   integer  15
---@field VA_VCF   integer  16
---@field PHASE_DISTORTION integer  17
---@field WAVE_TERRAIN integer  19
---@field STRING_MACHINE integer  20
---@field CHIPTUNE integer  21
---@field RIDE     integer  22
---@field SIX_OP   integer  18
---@field LOWPASS  integer  0
---@field HIGHPASS integer  1
---@field BANDPASS integer  2
---@field NOTCH    integer  3
synth = {}

---Starts a voice on the SFX volume bus, for a sound effect, and returns its
---id. Use this for sound effects (jumps, coins, lasers, and `.wav` files
---through a sample part); the voice rides the pause-menu SFX slider.
---Callable from `_init`, `_update`, or `_draw`. A self-terminating shape
---(`AHD` / `DRUM`) plays a fire-and-forget one-shot, so ignore the id. An
---`ADSR` voice sustains until you call `synth.stop(id)`, so keep the id for
---held notes, sirens, charge-ups. Up to 128 voices play at once (shared
---across both buses); one more steals the quietest. A device that can't mix
---them all plays fewer, never under 16. A voice plays one instrument: up to
---two parts listed under `parts`, each placed by `transpose`, `detune`,
---`pin` and `delay`; `synth.stop` releases both and cancels a part still
---waiting out its delay.
---@param opts Nekomata.SynthOpts
---  `model` a `synth.*` model (default `synth.VA`), shaped by
---  `harmonics`, `timbre` and `morph` (`0..1`, default 0.5); a part
---  with the retired `wave` or `param` is an error that says how to
---  migrate. `dx7` the DX7 voice `synth.SIX_OP` plays: `"e_piano"` (default),
---  `"bell"`, `"bass"`, `"brass"`, or the hex digits `nekomata dx7 file.syx`
---  prints for a voice of yours; `words` the words `synth.SPEECH` speaks,
---  each `require("words.<name>")` of a word file `nekomata word file.wav
---  -o words/<name>.lua` wrote, `harmonics` picking one. A model's tone,
---  every control `0..1`:
---  `filter` a `synth.*` filter type (default none) with `cutoff` (16 Hz at
---  0 to 16 kHz at 1, default 1) and `resonance` (default 0); `amp` its
---  level (default 1, up to 8 to make a quiet model louder); `aux` crossfades to the model's aux output (default
---  0, the main one); `low_pass_gate = true` closes filter and level after
---  each note over `gate_decay`, brighter with `gate_color` (each default
---  0.5): given no envelope, the gate alone shapes the level and the voice
---  ends once it closes; models that shape their own decay skip the gate.
---  `freq` Hz (default 440);
---  `volume` `0..1` (default 1); `shape` a `synth.AHD/ADSR/DRUM` envelope (default AHD, but a
---  model that shapes its own decay, STRING to HI_HAT, SIX_OP and RIDE, given no
---  envelope plays at full level, releases its note after a second and
---  ends once it falls silent; give it an ADSR to hold longer); `attack`
---  `hold` `decay` `release` envelope times in ms; `sustain` `0..1` ADSR
---  level (default 1); `slide` pitch bend in semitones (+up/-down) reached
---  over `slide_ms` then held (default 0; `slide_ms` defaults to `decay`):
---  the arcade jump/coin/laser knob.
---  `mods` up to four modulators, each an envelope or an LFO aimed at a
---  parameter: `dest` a `synth.LEVEL/PITCH/HARMONICS/TIMBRE/MORPH/`
---  `CUTOFF/RESONANCE/AUX/DEGRADE/PAN` destination, or a sample part's
---  `START/LOOP_START/LENGTH` (default LEVEL), and `amount`
---  (default 1). An envelope takes `shape` (default AHD) and its times in
---  ms (defaults as above); an LFO takes `lfo`, a `synth.LFO_*` shape, and
---  either `rate` in Hz (default 1) or `sync`, a `synth.SYNC_*` beat
---  division locked to the song's tempo (120 bpm outside a song). They replace the envelope and slide
---  of the short form (`shape`, `attack`, `slide`, ...), so don't mix the
---  two. An envelope on the level may take `model_gate`, the ms after which
---  the part's model is released, whatever the note's length: a struck
---  model or gated part given no envelope plays as with an ADSR of attack
---  0, decay 0, sustain 1, release 1000 and `model_gate = 1000`. Without
---  it, `mods` hold the model for the whole note. ADSR modulators, and
---  any aimed at the level, release on `synth.stop`; an AHD or DRUM one
---  aimed elsewhere runs its course. A `hold` of `synth.FOREVER` holds forever.
---  The voice ends when a LEVEL envelope at amount 1 runs out; with none
---  (a LEVEL envelope below amount 1, a level LFO, no level modulator) it
---  is a held note: it plays until `synth.stop`, then fades over 5 ms. An
---  LFO never ends a voice.
---@return integer id  pass to `synth.stop`
function synth.sfx(opts) end

---Starts a voice on the Music volume bus, for synthesized music, and returns
---its id. Use this for synthesized music (bass lines, pads, arps); the voice
---rides the pause-menu MUSIC slider, so a player lowering Music quiets it as
---expected. Takes the same `opts` as `synth.sfx` (typically `shape =
---synth.ADSR` for sustained tones); see `synth.sfx` for the field reference.
---Hold the id to `synth.stop` or `synth.set_freq` the voice (e.g. retune a
---pad on a chord change).
---@param opts Nekomata.SynthOpts
---@return integer id  pass to `synth.stop`
function synth.music(opts) end

---Releases a voice: it goes into its envelope's release. A no-op if no live
---voice matches. Self-terminating one-shots don't need this.
---@param id integer  an id returned by `synth.sfx` or `synth.music`
function synth.stop(id) end

---Releases every voice.
function synth.stop_all() end

---True while the voice still sounds. That is from the call that started it
---until it runs out, is stolen, or a `synth.stop` has released it to silence
---(the release tail still counts). False for an unknown id. There is no
---check by instrument: keep the ids you need.
---@param id integer  an id returned by `synth.sfx` or `synth.music`
---@return boolean
function synth.is_playing(id) end

-- ## Synth: change a playing voice

---Changes the frequency of a playing voice, in Hz. The pitch moves at once
---but click-free (the oscillator phase is continuous), so call it every
---frame for portamento / vibrato / sirens. A no-op if the voice has ended.
---@param id   integer  an id returned by `synth.sfx` or `synth.music`
---@param freq number   new frequency in Hz
function synth.set_freq(id, freq) end

---Changes the volume of a playing voice, `0..1`, for swells and fades. Rides
---on top of the voice's bus level (the SFX or MUSIC slider). The change
---ramps in over about 5 ms so it doesn't click. A no-op if the voice has
---ended.
---@param id     integer  an id returned by `synth.sfx` or `synth.music`
---@param volume number   `0..1`
function synth.set_volume(id, volume) end

---Moves a voice left (`-1`) or right (`1`) of its instrument's pan. It moves
---every part together, added to each part's `pan`, and the sum is clamped to
---`-1..1`. Call it every frame to make a sound follow something across the
---screen. The change glides over about 5 ms so it doesn't click; called
---before the voice has sounded (right after `synth.sfx`), it lands at once.
---The delay hears the voice where it sits, so its echoes follow it (all of
---them at a delay `width` of `0`); the reverb's room stays on both sides. A
---no-op if the voice has ended.
---@param id  integer  an id returned by `synth.sfx` or `synth.music`
---@param pan number   `-1..1`: `-1` hard left, `0` the instrument's own place, `1` hard right
function synth.set_pan(id, pan) end

-- ## Synth: spaces

---Switches the sends to the space `sends/<name>.lua`; no name = the default
---space, `sends.lua`. The sends are the reverb and the delay. The switch
---applies at once and tails already ringing ring on. Raises an error naming
---the file looked for when there is no such space.
---@param name? string  a space's file name, without `sends/` and `.lua`
function synth.space(name) end

-- ## Synth: notes to frequencies

---The frequency in Hz of a note name, such as `"C#4"` (A4 = 440). Accepts a
---letter `A`-`G` (any case), optional accidental `#`/`b`, and an octave
---digit (`"A3"`, `"C#4"`, `"Db4"`). The rest token `"-"` or `nil` returns 0.
---Errors on a bad letter, missing octave, or double accidental — same token
---grammar `song.compile` parses.
---@param name string  a note name like `"A3"`, or `"-"` for a rest
---@return number freq  frequency in Hz, or 0 for a rest
function util.note(name) end

---The frequency in Hz of a MIDI note number (69 = A4 = 440). It is 12-tone
---equal temperament. `nil` defaults to MIDI 69. A negative number is a
---lower note still: -1 is about 7.7 Hz. The pitch math behind step strings,
---exposed for hand-rolled scheduling.
---@param midi? number  MIDI note number (default 69)
---@return number freq  frequency in Hz
function util.midi_to_freq(midi) end

-- ## Synth: instrument options

---An instrument: the fields of one part, or `parts` with up to two that
---sound as one voice.
---@class Nekomata.SynthOpts: Nekomata.SynthPart
---@field freq?   number  the note in Hz (default 440)
---@field volume? number  `0..1` over every part (default 1)
---@field reverb? number  `0..1`: how much of the voice feeds the shared reverb (default 0, dry). Counted after its volume and bus slider
---@field delay_send? number  `0..1`: how much of the voice feeds the shared delay (default 0, dry). Counted after its volume and bus slider. Not a part's `delay`, its start offset
---@field pan? number  `-1..1`: where the instrument sits, `-1` hard left, `1` hard right (default 0). Each part in `parts` adds its own `pan`. `synth.set_pan` moves a voice from it
---@field parts?  Nekomata.SynthPart[]  one or two tables with the part fields below; more is an error

---One part of an instrument: its model, its tone, its envelope and slide,
---and where it sits against the note. See `synth.sfx` for the sound fields.
---@class Nekomata.SynthPart
---@field model?     integer  the part's model, such as `synth.FM2` (default `synth.VA`)
---@field sample?    string   play `sfx/<sample>.wav` in place of a model. Mono or stereo, PCM or float, at its recorded speed on C4, in its `play_mode` over the stretch `start`, `loop_start` and `length` choose; not beside `model`
---@field play_mode? integer  how a sample plays, such as `synth.PING_PONG` (default `synth.FORWARD`). One of `synth.FORWARD/REVERSE/FORWARD_LOOP/REVERSE_LOOP/PING_PONG/REVERSE_PING_PONG`: a looping mode loops until the level modulator releases the part, one that doesn't ends the part at the stretch's end
---@field start?     number   where a sample part's stretch starts, `0..1` of the sample (default 0)
---@field loop_start? number  where a looping mode's loop starts, `0..1` of the sample (default 0). One before `start` loops from `start`
---@field length?    number   how long the stretch is from `start`, `0..1` of the sample (default 1); it stops at the sample's end
---@field slices?    integer  cut the sample into this many slices, `1..128`, one per note from C0 up (default 1, off). They are equal: C0 plays the first, each note up the next, at the sample's recorded speed (transpose, detune and pin still move it); notes above the last slice play nothing
---@field degrade?   number   lo-fi crunch, `0..1`, of a model or a sample (default 0, off). It lowers its sample rate, holding each frame for up to 64 mixer samples (a sample isn't interpolated above 0)
---@field harmonics? number   model control `0..1` (default 0.5)
---@field timbre?    number   model control `0..1` (default 0.5)
---@field morph?     number   model control `0..1` (default 0.5)
---@field dx7?       string   the DX7 voice `synth.SIX_OP` plays, such as `"bell"` (default `"e_piano"`). See `synth.sfx`
---@field words?     string[] the words `synth.SPEECH` speaks, up to 32, each `require("words.<name>")`. Each is a file `nekomata word` wrote or a factory word copied into the project (see `synth.sfx`)
---@field filter?    integer  the filter type, such as `synth.LOWPASS` (default none)
---@field cutoff?    number   filter cutoff `0..1`, 16 Hz to 16 kHz (default 1)
---@field resonance? number   filter resonance `0..1` (default 0)
---@field amp?       number   the part's level `0..8` (default 1); above 1 makes up a quiet model
---@field aux?       number   crossfade from the model's main output, 0, to its aux output, 1 (default 0)
---@field low_pass_gate? boolean  close filter and level together over `gate_decay` on each note-on (default false)
---@field gate_decay? number  low-pass gate decay `0..1` (default 0.5)
---@field gate_color? number  low-pass gate colour `0..1` (default 0.5)
---@field shape?     integer  the envelope's shape, `synth.AHD`, `synth.ADSR` or `synth.DRUM` (default AHD)
---@field attack?    number   the envelope's attack time in ms
---@field hold?      number   the envelope's hold time in ms
---@field decay?     number   the envelope's decay time in ms
---@field sustain?   number   ADSR level `0..1` (default 1)
---@field release?   number   the envelope's release time in ms
---@field slide?     number   pitch bend in semitones, reached over `slide_ms`
---@field slide_ms?  number   slide window in ms (defaults to `decay`)
---@field transpose? number   semitones from the note (default 0)
---@field detune?    number   cents from the note (default 0)
---@field pin?       number   a fixed pitch in Hz, played whatever the note
---@field delay?     number   ms after the note-on before the part starts
---@field pan?       number   `-1..1`, in a `parts` entry: how far the part sits left or right of the instrument's `pan` (default 0). The two and a `synth.set_pan` add up, clamped to `-1..1`
---@field mods?      Nekomata.SynthModulator[]  up to four modulators (envelopes, or LFOs with `lfo` set), in place of `shape` to `slide`

---A modulator: an envelope, or an LFO with `lfo` set, that moves one parameter.
---@class Nekomata.SynthModulator
---@field dest?    integer  the parameter it moves, such as `synth.PITCH` (default `synth.LEVEL`)
---@field amount?  number   how far it moves it; semitones for `synth.PITCH` (default 1)
---@field shape?   integer  an envelope's shape, `synth.AHD`, `synth.ADSR` or `synth.DRUM` (default AHD)
---@field attack?  number   an envelope's attack time in ms
---@field hold?    number   an envelope's hold time in ms; `synth.FOREVER` never ends
---@field decay?   number   an envelope's decay time in ms
---@field sustain? number   an ADSR envelope's level `0..1` while the note is held (default 1)
---@field release? number   an envelope's release time in ms
---@field model_gate? number  ms after which a `synth.LEVEL` envelope releases the part's model (default: at the note's end). An error on any other modulator
---@field lfo?     integer  an LFO's shape, such as `synth.LFO_SINE`; makes this an LFO
---@field rate?    number   an LFO's speed in Hz (default 1)
---@field sync?    integer  an LFO's cycle as a note value, such as `synth.SYNC_1_8`, in place of `rate`

-- ## Synth: models

---The models, for a part's `model`.
synth.VA = 0
synth.WAVESHAPING = 1
synth.FM2 = 2
synth.FORMANT = 3
synth.ADDITIVE = 4
synth.WAVETABLE = 5
synth.CHORDS = 6
synth.SPEECH = 7
synth.SWARM = 8
synth.FILTERED_NOISE = 9
synth.PARTICLE = 10
synth.STRING = 11
synth.MODAL = 12
synth.BASS_DRUM = 13
synth.SNARE = 14
synth.HI_HAT = 15
synth.VA_VCF = 16
synth.PHASE_DISTORTION = 17
synth.WAVE_TERRAIN = 19
synth.STRING_MACHINE = 20
synth.CHIPTUNE = 21
synth.RIDE = 22
synth.SIX_OP = 18

-- ## Synth: filters

---The filter types, for a part's `filter`.
synth.LOWPASS = 0
synth.HIGHPASS = 1
synth.BANDPASS = 2
synth.NOTCH = 3

-- ## Synth: envelope shapes

---The envelope shapes, for a part's or a modulator's `shape`.
synth.AHD = 0
synth.ADSR = 1
synth.DRUM = 2
---An envelope `hold` that never ends (`math.huge` ms). For example, a pitch
---ramp that stays where it got to; it saves as such in an instrument file.
synth.FOREVER = math.huge

-- ## Synth: sample play modes

---The play modes of a sample, for a part's `play_mode`.
synth.FORWARD = 0
synth.REVERSE = 1
synth.FORWARD_LOOP = 2
synth.REVERSE_LOOP = 3
synth.PING_PONG = 4
synth.REVERSE_PING_PONG = 5

-- ## Synth: modulator destinations

---What a modulator moves, for its `dest`.
synth.LEVEL = 0
synth.PITCH = 1
synth.HARMONICS = 2
synth.TIMBRE = 3
synth.MORPH = 4
synth.CUTOFF = 5
synth.RESONANCE = 6
synth.AUX = 7
synth.DEGRADE = 8
synth.START = 9
synth.LOOP_START = 10
synth.LENGTH = 11
synth.PAN = 12

-- ## Synth: LFO shapes

---The LFO shapes, for a modulator's `lfo`.
synth.LFO_TRIANGLE = 0
synth.LFO_SINE = 1
synth.LFO_RAMP_UP = 2
synth.LFO_RAMP_DOWN = 3
synth.LFO_SQUARE = 4

-- ## Synth: LFO beat divisions

---How long an LFO's cycle lasts, as a note value, for a modulator's `sync`. A `T` is a triplet.
synth.SYNC_4_1 = 0
synth.SYNC_2_1 = 1
synth.SYNC_1_1 = 2
synth.SYNC_1_2 = 3
synth.SYNC_1_4 = 4
synth.SYNC_1_8 = 5
synth.SYNC_1_16 = 6
synth.SYNC_1_32 = 7
synth.SYNC_1_4T = 8
synth.SYNC_1_8T = 9
synth.SYNC_1_16T = 10

-- ## Songs: write and compile

---Synth music: rows of chains of phrases, up to 8 tracks, on the Music
---volume bus. In a **song** each row has up to 8
---**tracks**, each **song cell** a **chain** or empty, each chain a list of
---**phrases**. Every track plays the same row at the same time. A row lasts
---as long as its longest chain, in beats; a shorter chain repeats to fill it
---and is cut off at its end, and an empty song cell is silence for its row.
---Play goes down the rows as their **row markers** say, and stops after the
---last. A phrase plays at its own `steps_per_beat` against the song's `bpm`,
---and every track starts on the same sample, so the tracks meet on every
---beat. Songs ride the music bus (the pause-menu Music slider), keep time
---with the audio rather than the frame rate, and pause with the pause menu.
---Two-phase: `compile` a song once, then `play` the returned handle.
---@class Nekomata.Song
song = {}

---One step of a phrase's token array, as a table
---(`{ note = "A3", volume = 0.8 }`).
---@class Nekomata.Step
---@field note string  a note (`"A3"`), `"-"` (rest) or `"&"` (tie)
---@field volume? number  step volume, 0 to 1
---@field cmd? string  step command in the first command column: type and two hex digits, `"KIL03"`
---@field cmd2? string  step command in the second command column
---@field cmd3? string  step command in the third command column
---@field instrument? string  one of the song's instruments, from this step until a step names another

---A phrase: one track's steps, with its own step rate and the instrument
---it starts on. A step table can name another (`instrument = "bass"`),
---which plays from that step until a step names another.
---@class Nekomata.Phrase
---@field steps string|(string|Nekomata.Step)[]  a step string such as `"A3, -, C#4, &"`, or a table of them. See `song.compile`
---@field steps_per_beat? number  steps per beat of the song's tempo (default 4)
---@field instrument? string  the name of one of the song's `instruments`; optional when the first step names one

---A chain entry: a phrase's name, or a table naming it and the whole
---semitones that shift every note of it (`transpose`, default 0).
---@alias Nekomata.ChainEntry string|{ phrase: string, transpose?: number }

---A row: up to 8 song cells, one per track, and its row markers. Each cell
---is a chain's name, or `false` (or `""`) for an empty one, and each marker
---acts at the row's end.
---@class Nekomata.SongRow
---@field [integer] string|false  the chain each track plays, by name, from the left; `false` = none
---@field loop_start? boolean  where a `loop_back` returns to
---@field loop_back? boolean  at its end, play goes to the nearest `loop_start` at or above it, or to row 0
---@field stop? boolean  the song ends when this row does

---A song's data, the shape a song file holds.
---@class Nekomata.SongData
---@field bpm? number  beats per minute (default 120)
---@field instruments table<string, Nekomata.SynthOpts>  instruments by name, each often `require("instruments.<name>")`
---@field phrases table<string, Nekomata.Phrase>  phrases by name (1 to 8 of `a-z`, `0-9`, `_`, as chain names)
---@field chains table<string, Nekomata.ChainEntry[]>  chains by name, each 1 to 16 phrase names or `{ phrase = "a", transpose = 2 }`. The transpose is in semitones
---@field rows Nekomata.SongRow[]  the rows, played top to bottom as their row markers say

---Checks a song and returns its handle; a mistake raises an error that says
---where it is. The mistakes are an unknown phrase, chain or instrument name,
---a bad step, a row of more than 8 tracks, a chain of more than 16 entries,
---a fractional transpose, a chain or phrase name not 1 to 8 of `a-z`, `0-9`
---and `_`, an unknown key on a row, a row marker that isn't a boolean, or a
---loop whose rows hold no chain. The error names the phrase and step, the
---chain and entry, or the row and track. A song that still has the retired
---`loop` field raises an error naming `nekomata migrate`: a row's `loop_back
---= true` says it now.
---
---A phrase's `steps` is a **step string**, comma-separated tokens, one
---per step: a scientific-pitch note (`"A3"`, `"C#4"`, `"Db4"`), a rest
---`"-"` (release the voice), or a tie `"&"` (hold the previous note). Or
---it is a token array (`{ "A3", "&", ... }`) whose elements may be step
---tables (`{ note = "A3", volume = 0.2, cmd = "KIL03" }`, a
---`Nekomata.Step`).
---
---`volume` is the step's volume, from 0 to 1: the step plays at its
---instrument volume × the step volume. On a tie it changes the held
---note's volume from that step on, so ties can fade a long note.
---
---`cmd`, `cmd2` and `cmd3` are the step's **step commands**, one per
---**command column**, gaps allowed: three upper-case letters and two
---upper-case hex digits (`"ARP37"`, `"DEL02"`), on a note, tie or rest
---table. Of two of the same type in one step the rightmost plays (`PVB`
---and `PVX` count as one); different types all apply. A step has six
---**ticks**. manual/step-commands.md lists every type and says what each
---does. A **glide** is `PSL` on a note: it glides in from the pitch the track last
---played over that many ticks. The step slide (`slide = true`) is retired:
---a step with `slide` is an error that says to run `nekomata migrate`.
---
---Each instrument has the same fields as `synth.sfx` opts, `parts`
---included, with a `shape` field (`synth.AHD` / `synth.ADSR` /
---`synth.DRUM`, default AHD); `synth.ADSR` sustains across rests so ties
---ring out.
---@param data Nekomata.SongData
---@return integer handle  pass to `song.play` / `song.jump` / `song.stop` / `song.row` / `song.position`
function song.compile(data) end

-- ## Songs: play

---Starts a song at once from `row`, 0-based (default 0). A playing song
---plays on. Raises on a row the song doesn't have. No-op on an unknown
---handle. At most 8 songs play at once: playing another while 8 play does
---nothing and logs a warning.
---@param handle integer  a handle from `song.compile`
---@param row? integer  the row to start at, 0-based; default 0
function song.play(handle, row) end

---Moves a playing song to `row`, 0-based, when its playing row ends. The
---jump comes on the beat and wins over that row's `loop_back` and `stop`,
---and `row`'s own markers apply after it. A second jump before then replaces
---the first. Raises on a row the song doesn't have; no-op on a song that
---isn't playing.
---@param handle integer  a handle from `song.compile`
---@param row integer  the row to play next, 0-based
function song.jump(handle, row) end

---Stops a song and forgets its handle. Its voices are released. No-op on an
---unknown handle.
---@param handle integer  a handle from `song.compile`
function song.stop(handle) end

---Stops every song and releases their voices. Live reload and reset
---already call it, and every handle is invalid afterwards. A song also
---forgets its handle once it ends, at a `stop` marker or after its last row.
function song.stop_all() end

---The row a song is on, 0-based; nothing unless it's playing. The row is the
---same for every track, and nothing is returned for an unknown handle, a
---song not yet played, or one that has ended. Safe to poll every frame for
---syncing to a section.
---@param handle integer  a handle from `song.compile`
---@return integer? row
function song.row(handle) end

---Track 0 to 7's row, entry and step, 0-based: `row, nil, nil` when silent,
---nothing unless playing. They are the song's row, the entry of that row's
---chain, and the step of that entry's phrase. Every track reports the same
---row. A track silent on its row (an empty song cell, or after a `HOPFF`)
---returns `row, nil, nil`; an unknown handle, a song not yet played, or one
---that has ended returns nothing. Safe to poll every frame for syncing
---visuals to the music.
---@param handle integer  a handle from `song.compile`
---@param track integer  the track, 0 to 7: a row's song cells from the left
---@return integer? row
---@return integer? entry
---@return integer? step
function song.position(handle, track) end

-- ## Input: actions

---The input actions, each fired by a key, a gamepad button or a stick.
---Each is a union over a keyboard key, gamepad
---buttons, and analog-stick directions. Each key and each gamepad button
---fires exactly one action; Start opens the pause menu and is never an
---action, and Guide and the stick clicks fire nothing. The arrow keys
---fire no action: on keyboard they are stick 2 (see `input.stick`).
---
---- LEFT:   A, dpad left, left stick left
---- RIGHT:  D, dpad right, left stick right
---- UP:     W, dpad up, left stick up
---- DOWN:   S, dpad down, left stick down
---- BTN1:   J; confirm: south face (Xbox A, PS Cross), east on Switch (A)
---- BTN2:   K; cancel: east face (Xbox B, PS Circle), south on Switch (B)
---- BTN3:   L; north face (Xbox Y, PS Triangle, Switch X)
---- BTN4:   `;` (semicolon); west face (Xbox X, PS Square, Switch Y)
---- L1:     U; left bumper (Xbox LB, PS L1, Switch L)
---- L2:     7; left trigger pulled halfway (Xbox LT, PS L2, Switch ZL)
---- R1:     O; right bumper (Xbox RB, PS R1, Switch R)
---- R2:     9; right trigger pulled halfway (Xbox RT, PS R2, Switch ZR)
---- SELECT: Tab; Select (Xbox View, PS Share, Switch -)
---
---Mouse buttons (separate from the action constants above):
---
---- MOUSE_LEFT:   left mouse button
---- MOUSE_RIGHT:  right mouse button
---- MOUSE_MIDDLE: middle mouse button (wheel click)
---
---Touch points (see `input.touch`):
---
---- MAX_TOUCHES: how many touch points the engine tracks (8)
---
---Source identifiers for `input.last_source()` and the source-aware
---`input.mapping_for`:
---
---- SOURCE_KEYBOARD: "keyboard"
---- SOURCE_GAMEPAD:  "gamepad"
---@class Nekomata.Input
---@field LEFT             integer
---@field RIGHT            integer
---@field UP               integer
---@field DOWN             integer
---@field BTN1             integer
---@field BTN2             integer
---@field BTN3             integer
---@field BTN4             integer
---@field L1               integer
---@field L2               integer
---@field R1               integer
---@field R2               integer
---@field SELECT           integer
---@field SOURCE_KEYBOARD  string  `"keyboard"`, from `input.last_source`
---@field SOURCE_GAMEPAD   string  `"gamepad"`, from `input.last_source`
input = {}

---True the frame `action` goes down; `player` 1 to 4 = only on their device,
---none = anyone's. Any source bound to the action counts. A player who
---hasn't joined (see `input.joined`) reads false.
---@param action integer  an input action: input.LEFT / RIGHT / UP / DOWN / BTN1 … BTN4 / L1 / L2 / R1 / R2 / SELECT
---@param player? integer  1 to 4: only this player's device; omitted or nil = anyone's
---@return boolean
function input.pressed(action, player) end

---True while `action` is held; `player` as in `input.pressed`.
---@param action integer  an input action: input.LEFT / RIGHT / UP / DOWN / BTN1 … BTN4 / L1 / L2 / R1 / R2 / SELECT
---@param player? integer  1 to 4: only this player's device; omitted or nil = anyone's
---@return boolean
function input.held(action, player) end

---True the frame `action` is let go; `player` as in `input.pressed`.
---@param action integer  an input action: input.LEFT / RIGHT / UP / DOWN / BTN1 … BTN4 / L1 / L2 / R1 / R2 / SELECT
---@param player? integer  1 to 4: only this player's device; omitted or nil = anyone's
---@return boolean
function input.released(action, player) end

---The name of an action's key or button, such as "J", to show in a hint. It
---is the primary binding on the active input source: "J" on keyboard; "A",
---"Cross" or "B" for BTN1 on an Xbox, PlayStation or Switch pad, and "LB",
---"L1" or "L" for L1. Follows the game's `default_keys` and `default_pad`,
---and any remap the player set in the pause menu. Useful for rendering
---contextual control prompts. Returns `nil` for unknown actions or when the
---active source has no binding for `action`. With `player`, labels that
---player's own device, `nil` until they join.
---@param action integer  an input action: input.LEFT / RIGHT / UP / DOWN / BTN1 … BTN4 / L1 / L2 / R1 / R2 / SELECT
---@param player? integer  1 to 4: only this player's device; omitted or nil = anyone's
---@return string?
function input.mapping_for(action, player) end

---Which kind of device was used last, `input.SOURCE_KEYBOARD` or
---`input.SOURCE_GAMEPAD`. Switches only when a *bound* input fires, so menu
---keys and idle activity don't flip it.
---
---With `player`, the kind of device that player joined with, `nil` until
---they join. A player on the touch overlay reads as the keyboard.
---@param player? integer  1 to 4; omitted or nil = anyone
---@return string  one of input.SOURCE_KEYBOARD / input.SOURCE_GAMEPAD; `nil` only for a `player` who hasn't joined
function input.last_source(player) end

-- ## Input: sticks and triggers

---Stick `n`, 1 = left or 2 = right (arrow keys on keyboard), as `x, y` in
---`-1..1`. x grows right, y grows down, like screen coords. A radial
---deadzone swallows drift: a resting stick reads exactly `0, 0` and the
---range past the deadzone is rescaled so small tilts start from zero and
---full tilt reads length 1. With several pads connected it reads the most
---recently active one, the same pad that drives the glyphs. The left stick
---also fires the direction actions as before.
---
---Keyboard and touch fallback: when the last source isn't a pad, stick 1
---reads the held direction actions (WASD or the touch d-pad) and stick 2
---the held arrow keys, each as ±1 per axis (diagonals normalised to
---length 1). On touch, `_config()`'s `touch_stick` adds a stick to the
---overlay for either one (a finger on it wins over any source); without
---the right one, stick 2 reads `0, 0` there. An arrow
---key bound to an action, by the player or by the game's `default_keys`,
---stops feeding stick 2. To tell a real
---analog pad from the fallback, check
---`input.last_source() == input.SOURCE_GAMEPAD`.
---
---With `player`, reads that player's own device, and `0, 0` until they
---join.
---
---Any `n` other than 1 or 2 raises an argument error.
---@param n integer  1 (left stick) or 2 (right stick)
---@param player? integer  1 to 4; omitted or nil = anyone
---@return number x  -1 (left) .. 1 (right)
---@return number y  -1 (up) .. 1 (down)
function input.stick(n, player) end

---Trigger `n`, 1 = L2 or 2 = R2, from 0 (released) to 1 (fully pulled). The
---`L2` and `R2` actions fire once their trigger reaches 0.5, so a game that
---only wants buttons never needs this. Pads that report their triggers as
---buttons read 0 or 1. So does every pad where the platform reports no
---analog trigger axis (web browsers, Android before the pad's first motion
---event); there `L2`/`R2` fire at the platform's own press point, not at
---half pull. With several pads connected it reads the most recently active
---one, the same pad that drives the glyphs.
---
---On a pad it reads the physical trigger, whatever `L2` and `R2` are
---bound to: `input.trigger(1)` is the left trigger even in a game or for
---a player that swaps them.
---
---Keyboard and touch fallback: when the last source isn't a pad, it
---reads 1 while the `L2`/`R2` action is held and 0 otherwise.
---
---With `player`, reads that player's own device, and 0 until they join.
---
---Any `n` other than 1 or 2 raises an argument error.
---@param n integer  1 (left trigger) or 2 (right trigger)
---@param player? integer  1 to 4; omitted or nil = anyone
---@return number  0 (released) .. 1 (fully pulled)
function input.trigger(n, player) end

-- ## Input: players

---True while that player has a device. A device (the keyboard, the touch
---overlay, or one gamepad) that belongs to nobody joins the first time it
---presses an action, as the lowest free player number, and that press
---already counts as the player's. A gamepad that disconnects frees its
---number. Presses in the pause menu join nobody. The engine doesn't pause
---when a player leaves: check this to decide.
---
---Any `player` that isn't a whole number from 1 to 4 raises an argument
---error, here and in every input function that takes one.
---@param player integer  1 to 4
---@return boolean
function input.joined(player) end

---Frees every player number, for example when a join screen opens. Each
---device joins again on its next press; a button already held doesn't count.
---A reset does this too, live reload doesn't.
function input.clear_players() end

-- ## Input: mouse

---The mouse buttons.
---@class Nekomata.Input
---@field MOUSE_LEFT       integer
---@field MOUSE_RIGHT      integer
---@field MOUSE_MIDDLE     integer

---The mouse's `x, y` in game-space pixels. It lines up with `gfx.*` coords
---regardless of window size or pixel-perfect scaling. When the cursor sits
---over the letterbox bars, the values fall outside `0..neko.GAME_W` /
---`0..neko.GAME_H` — bounds-check before treating them as in-game coords.
---@return integer x  game-space x in pixels
---@return integer y  game-space y in pixels
function input.mouse() end

---True the frame a mouse button goes down.
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_pressed(button) end

---True while a mouse button is held.
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_held(button) end

---True the frame a mouse button is let go.
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_released(button) end

---True when the mouse is over a rectangle, in game-space pixels. It has to
---be inside the window; the coords are those of `input.mouse` and `gfx.*`.
---Left/top edges are inside, right/bottom edges (`x + w`, `y + h`) are
---outside. Pass the whole game area, `0, 0, neko.GAME_W, neko.GAME_H`, to
---check the cursor is over the play area rather than the letterbox bars.
---@param x number  left edge, game-space pixels
---@param y number  top edge, game-space pixels
---@param w number  width in game-space pixels
---@param h number  height in game-space pixels
---@return boolean
function input.mouse_over(x, y, w, h) end

---How far the wheel turned this frame: above 0 = up, below 0 = down. 0 when
---no scroll. Floats are supported, so trackpad swipes can emit fractional
---values; match against `> 0` / `< 0` rather than equality with 1 / -1.
---@return number
function input.mouse_scroll() end

---How far the mouse moved this frame, `dx, dy` in game-space pixels. It is
---positive to the right and down, with fractions. Use it to steer by
---movement, with the mouse held by `input.set_mouse_grabbed(true)`: unlike
---`input.mouse()`, it doesn't stop at the sides of the view. To point at
---something, use `input.mouse()`.
---
---Returns `0, 0` while the game isn't being played (the pause menu, a
---script error, another window in front) and in the first frame after, in
---the frame the mouse is taken or let go, while a finger touches the
---screen, on Android, and in `nekomata check`.
---@return number dx
---@return number dy
function input.mouse_delta() end

---Shows or hides the mouse cursor over the game window. Persists until
---changed. Callable from `_init` so games can hide the cursor before the
---first frame draws (e.g. when rendering a custom in-game cursor).
---@param visible boolean  true to show, false to hide
function input.set_mouse_visible(visible) end

---True when the mouse cursor is shown over the window. Reflects the latest
---`input.set_mouse_visible` call synchronously, so it's safe to use as part
---of a toggle: `input.set_mouse_visible(not input.mouse_visible())`.
---@return boolean
function input.mouse_visible() end

---Keeps the mouse inside the game view, or lets it go. While it is held, the
---OS cursor is hidden, and `input.mouse()` still follows the movement but
---stops at the sides of the view, so draw a cursor of your own.
---
---The engine lets go by itself in the pause menu, on a script error and
---while another window is in front, then takes the mouse again. A reset
---lets go for good. On the web the browser gives the mouse on the next
---click or key press, and Esc takes it back and opens the pause menu.
---@param grabbed boolean  true to hold the mouse, false to let it go
function input.set_mouse_grabbed(grabbed) end

---True while the mouse is held inside the game view. After
---`input.set_mouse_grabbed(true)` it turns true on the next frame, or on the
---web once the browser agrees: until then, ask the player to click.
---@return boolean
function input.mouse_grabbed() end

-- ## Input: touch

---@class Nekomata.Input
---@field MAX_TOUCHES      integer  how many fingers the engine follows (8)

---Where finger `i` is, `x, y` in game-space pixels, or `nil` when there's no
---such finger. Each finger keeps its 1-based index until it lifts, even when
---another finger lifts first; a new finger takes the lowest free index. On
---the frame a finger lifts, this still returns where it lifted. Positions
---use the same letterbox inversion as `input.mouse`, so a touch on the bars
---falls outside `0..neko.GAME_W` / `0..neko.GAME_H`. Indices outside
---`1..input.MAX_TOUCHES` read as no touch. Native desktop reports no touch
---points. Loop `for i = 1, input.MAX_TOUCHES` to visit them all.
---@param i integer  touch index, 1..input.MAX_TOUCHES
---@return integer? x  game-space x in pixels, nil when no touch
---@return integer? y  game-space y in pixels
function input.touch(i) end

---True the frame finger `i` lands.
---@param i integer  touch index, 1..input.MAX_TOUCHES
---@return boolean
function input.touch_pressed(i) end

---True while finger `i` is down.
---@param i integer  touch index, 1..input.MAX_TOUCHES
---@return boolean
function input.touch_held(i) end

---True the frame finger `i` lifts. `input.touch(i)` still reports the lift
---position on that frame.
---@param i integer  touch index, 1..input.MAX_TOUCHES
---@return boolean
function input.touch_released(i) end

---True while the player sees the on-screen touch buttons and sticks. A game
---gets that touch overlay from `_config().touch_buttons` and `touch_stick`.
---Check it each frame to name them in a hint, where
---`input.mapping_for(action)` would name a key: in a browser the overlay can
---appear while the game runs. Stays true when the player picks up a gamepad,
---so check `input.last_source()` too. False in `_init`, on native desktop,
---in `nekomata check`, and for the buttons the website adds to a game that
---asks for no overlay.
---@return boolean
function input.touch_overlay_visible() end

-- ## Input: keys

---Keyboard keys, read past the action keymap: prefer actions for game input.
---@class Nekomata.Input
---@field KEY_A            integer
---@field KEY_B            integer
---@field KEY_C            integer
---@field KEY_D            integer
---@field KEY_E            integer
---@field KEY_F            integer
---@field KEY_G            integer
---@field KEY_H            integer
---@field KEY_I            integer
---@field KEY_J            integer
---@field KEY_K            integer
---@field KEY_L            integer
---@field KEY_M            integer
---@field KEY_N            integer
---@field KEY_O            integer
---@field KEY_P            integer
---@field KEY_Q            integer
---@field KEY_R            integer
---@field KEY_S            integer
---@field KEY_T            integer
---@field KEY_U            integer
---@field KEY_V            integer
---@field KEY_W            integer
---@field KEY_X            integer
---@field KEY_Y            integer
---@field KEY_Z            integer
---@field KEY_0            integer
---@field KEY_1            integer
---@field KEY_2            integer
---@field KEY_3            integer
---@field KEY_4            integer
---@field KEY_5            integer
---@field KEY_6            integer
---@field KEY_7            integer
---@field KEY_8            integer
---@field KEY_9            integer
---@field KEY_F1           integer
---@field KEY_F2           integer
---@field KEY_F3           integer
---@field KEY_F4           integer
---@field KEY_F5           integer
---@field KEY_F6           integer
---@field KEY_F7           integer
---@field KEY_F8           integer
---@field KEY_F9           integer
---@field KEY_F10          integer
---@field KEY_F11          integer
---@field KEY_F12          integer
---@field KEY_SPACE        integer
---@field KEY_ENTER        integer
---@field KEY_ESCAPE       integer
---@field KEY_TAB          integer
---@field KEY_BACKSPACE    integer
---@field KEY_DELETE       integer
---@field KEY_LEFT         integer
---@field KEY_RIGHT        integer
---@field KEY_UP           integer
---@field KEY_DOWN         integer
---@field KEY_LSHIFT       integer
---@field KEY_RSHIFT       integer
---@field KEY_LCTRL        integer
---@field KEY_RCTRL        integer
---@field KEY_LALT         integer
---@field KEY_RALT         integer
---@field KEY_BACKTICK     integer
---@field KEY_MINUS        integer
---@field KEY_EQUAL        integer
---@field KEY_LBRACKET     integer
---@field KEY_RBRACKET     integer
---@field KEY_BACKSLASH    integer
---@field KEY_SEMICOLON    integer
---@field KEY_APOSTROPHE   integer
---@field KEY_COMMA        integer
---@field KEY_PERIOD       integer
---@field KEY_SLASH        integer

---True the frame a keyboard key goes down. See `input.key_held` for the
---bypass-the-keymap caveat.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_pressed(key) end

---True while a keyboard key is held.
---
---Direct keyboard reads bypass the keymap override and gamepad
---bindings — prefer `input.held(action)` for game actions players
---should be able to remap or play with a controller. Use this for dev
---hotkeys (toggling debug overlays, F-key shortcuts) and for
---keyboard-and-mouse-only games.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_held(key) end

---True the frame a keyboard key is let go. See `input.key_held` for the
---bypass-the-keymap caveat.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_released(key) end

-- ## Util: math

---Helpers for math and geometry, in plain Lua. They keep no engine state.
---Source lives in `runtime/util.lua` — read it for full implementations or
---fork it if you want different semantics.
---@class Nekomata.Util
util = {}

---Keeps `v` between `lo` and `hi`.
---@param v number
---@param lo number
---@param hi number
---@return number
function util.clamp(v, lo, hi) end

---The sign of `v`: -1, 0 or 1.
---@param v number
---@return integer
function util.sign(v) end

---Rounds to the nearest whole number, halves up. Pixel snapping is the
---driving use case in 2D pixel-art games.
---@param v number
---@return integer
function util.round(v) end

---Moves `current` toward `target` by at most `max_delta`, never
---overshooting. Per-frame smoothing primitive — pass a delta
---scaled by `dt` for frame-rate independence.
---@param current number
---@param target number
---@param max_delta number
---@return number
function util.approach(current, target, max_delta) end

---The value between `a` and `b` at `t`: `a` at 0, `b` at 1. Values of `t`
---outside `[0, 1]` extrapolate (no clamping).
---@param a number
---@param b number
---@param t number
---@return number
function util.lerp(a, b, t) end

---Moves `v` from the range `start_a` to `end_a` into the range `start_b` to
---`end_b`. Useful for converting between value ranges, like from [-1; 1] to
---[0; 1] or from [0; 1] to [0; 255]. Example: `util.remap(128, 0,256,
---0,100)` will return 50, because 128 is exactly at half of the range 0 -
---256 and the half of the second range (0 - 100) is 50
---@param v number  value
---@param start_a number
---@param end_a number
---@param start_b number
---@param end_b number
---@return number
function util.remap(v, start_a, end_a, start_b, end_b) end

---Wraps `v` around, from `lo` up to but not `hi`. Useful for cyclic values
---like angles or looped indexing. Works for negative `v`: `util.wrap(-1, 0,
---4) == 3`.
---@param v number
---@param lo number
---@param hi number
---@return number
function util.wrap(v, lo, hi) end

---True and false in turn, `hz` changes a second at the time `t`, for
---blinking. Toggles `hz` times per second — the on/off interval is `1/hz`
---seconds. For invincibility flicker, UI blinks, low-health warnings.
---@param t number  seconds
---@param hz number  toggles per second
---@return boolean
function util.flash(t, hz) end

-- ## Util: easing

---Easing curves: each takes progress `t` in `[0, 1]` and returns the eased
---progress. They map 0 to 0 and 1 to 1 exactly, so a tween lands on both
---ends: `util.lerp(a, b, util.ease.sine_in_out(t))`. `_in` starts slow,
---`_out` ends slow, `_in_out` does both and passes 0.5 at the halfway point.
---A plain table: add or override curves by assigning to it.
---@class Nekomata.Ease
util.ease = {}

---Sine ease-in: starts slow, ends fast.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.sine_in(t) end

---Sine ease-out: starts fast, ends slow.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.sine_out(t) end

---Sine ease-in-out: slow at both ends, 0.5 at `t = 0.5`.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.sine_in_out(t) end

---Circular ease-in: sharper than sine, starts very slow.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.circ_in(t) end

---Circular ease-out: sharper than sine, ends very slow.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.circ_out(t) end

---Circular ease-in-out: slow at both ends, 0.5 at `t = 0.5`.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.circ_in_out(t) end

---Exponential ease-in: barely moves, then rushes to the end.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.expo_in(t) end

---Exponential ease-out: rushes off the start, then settles.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.expo_out(t) end

---Exponential ease-in-out: the sharpest `_in_out`, 0.5 at `t = 0.5`.
---@param t number  progress in `[0, 1]`
---@return number
function util.ease.expo_in_out(t) end

-- ## Util: vectors

---@class Nekomata.Vec2
---@field x number
---@field y number

---A vector `{x, y}` at an angle in radians, `len` long (default 1). Pair
---with `math.atan(dy, dx)` to convert any direction into a velocity.
---@param angle number  radians
---@param len? number   magnitude (default 1)
---@return Nekomata.Vec2
function util.vec_from_angle(angle, len) end

---The vector `v` made 1 long. Returns a new table; the input is unchanged. A
---zero vector returns `{x = 0, y = 0}`.
---@param v Nekomata.Vec2
---@return Nekomata.Vec2
function util.vec_normalize(v) end

---The distance between two points.
---@param a Nekomata.Vec2
---@param b Nekomata.Vec2
---@return number
function util.vec_dist(a, b) end

---The squared distance between two points. Cheaper than `vec_dist` (skips
---the sqrt); use for "is X closer than Y?" by comparing against `r * r`.
---@param a Nekomata.Vec2
---@param b Nekomata.Vec2
---@return number
function util.vec_dist_sq(a, b) end

-- ## Util: overlaps

---@class Nekomata.Rect
---@field x number
---@field y number
---@field w number
---@field h number

---@class Nekomata.Circ
---@field x number
---@field y number
---@field r number

---True when a point is inside a rectangle. Half-open: left/top edges are
---inside, right/bottom edges are outside. Matches typical sprite-rect hit
---testing.
---@param p Nekomata.Vec2
---@param r Nekomata.Rect
---@return boolean
function util.point_in_rect(p, r) end

---True when a point is inside a circle. Points on the boundary are
---considered outside.
---@param p Nekomata.Vec2
---@param c Nekomata.Circ
---@return boolean
function util.point_in_circ(p, c) end

---True when two rectangles overlap. Edge-adjacent rects are considered
---non-overlapping.
---@param a Nekomata.Rect
---@param b Nekomata.Rect
---@return boolean
function util.rect_overlap(a, b) end

---True when two circles overlap. Tangent circles are considered
---non-overlapping.
---@param a Nekomata.Circ
---@param b Nekomata.Circ
---@return boolean
function util.circ_overlap(a, b) end

---True when a circle and a rectangle overlap. Uses the closest-point method:
---clamp the circle center to the rect, test distance.
---@param c Nekomata.Circ
---@param r Nekomata.Rect
---@return boolean
function util.circ_rect_overlap(c, r) end

-- ## Util: layout

---@class Nekomata.Size
---@field w number
---@field h number

---Placement on one axis: at the start (left or top), centred (rounded
---down to a whole pixel), or at the end (right or bottom).
---@alias Nekomata.LayoutPlace "start"|"center"|"end"

---@class Nekomata.GridOpts
---@field gap? number  pixels between cells on both axes, 0 or more; default 0
---@field gap_x? number  pixels between columns; default `gap`
---@field gap_y? number  pixels between rows; default `gap`

---Splits `bounds` into `cols * rows` cells and returns them row by row;
---draws nothing. The cells have `opts.gap` pixels between them: cell `(col,
---row)` is at index `(row - 1) * cols + col`. The cells fill `bounds`
---exactly; space that doesn't divide evenly goes one pixel at a time, so
---cells differ by at most a pixel. Gaps that leave the cells no room raise
---an error.
---```lua
---for i, cell in ipairs(util.grid({ x = 8, y = 8, w = 144, h = 64 }, 4, 2, { gap = 4 })) do
---  gfx.rect(cell.x, cell.y, cell.w, cell.h, gfx.COLOR_WHITE)
---end
---```
---@param bounds Nekomata.Rect
---@param cols integer  columns, 1 or more
---@param rows integer  rows, 1 or more
---@param opts? Nekomata.GridOpts
---@return Nekomata.Rect[] cells  new tables, row-major
function util.grid(bounds, cols, rows, opts) end

---@class Nekomata.StackOpts
---@field gap? number  pixels between items, 0 or more; default 0
---@field align? Nekomata.LayoutPlace  where each item sits across the stack; "start", "center" or "end" (default "start")
---@field justify? Nekomata.LayoutPlace  where the whole stack sits along `bounds`; "start", "center" or "end" (default "start")

---Stacks items top to bottom in `bounds` and returns their rectangles; draws
---nothing. They are `opts.gap` pixels apart, in order. Each entry of `sizes`
---is a `{w, h}` table, or a bare number: a height that fills the bounds'
---width; sizes are 0 or more. `opts.align` places each item across (left,
---centre, right); `opts.justify` places the whole stack down `bounds` (top,
---centre, bottom). A stack taller than `bounds` overflows it.
---```lua
---local buttons = util.vstack({ x = 0, y = 0, w = neko.GAME_W, h = neko.GAME_H },
---  { { w = 80, h = 16 }, { w = 80, h = 16 } }, { gap = 4, align = "center", justify = "center" })
---```
---@param bounds Nekomata.Rect
---@param sizes (Nekomata.Size|number)[]
---@param opts? Nekomata.StackOpts
---@return Nekomata.Rect[] rects  new tables, one per entry of `sizes`
function util.vstack(bounds, sizes, opts) end

---Stacks items left to right in `bounds` and returns their rectangles; draws
---nothing. It is `util.vstack` on its side. A bare number in `sizes` is a
---width that fills the bounds' height; `opts.align` places each item down
---(top, centre, bottom) and `opts.justify` places the whole stack across
---(left, centre, right).
---@param bounds Nekomata.Rect
---@param sizes (Nekomata.Size|number)[]
---@param opts? Nekomata.StackOpts
---@return Nekomata.Rect[] rects  new tables, one per entry of `sizes`
function util.hstack(bounds, sizes, opts) end

-- ## Util: camera follow

---A camera that follows a target: pass its `x, y` to `gfx.camera` in
---`_draw`. It moves toward the target through a deadzone, with optional
---smoothing, kept inside level bounds. Keep it in `State` and advance it in
---`_update`, not `_draw`: `_update` gets the slow-mo-scaled `dt` and is
---skipped during hitstop and the pause menu, so the camera slows and stops
---with the game. It holds only plain fields, so it survives live reload;
---reassign any config field (say, `bounds` on a room change) and the next
---`update` or `snap` uses it.
---
---`x, y` stay floats: pass them to `gfx.camera`, which rounds them to
---whole pixels. With smoothing, draw the followed object at
---`util.round(cf.x) + util.round(p.x - cf.x)` (and likewise for `y`), not
---at its own rounded position, or it flickers by a pixel as the camera
---trails it.
---```lua
---function _init()
---  State = { cam = util.camera_follow{ deadzone_w = 32, deadzone_h = 24,
---    half_life = 0.1, bounds = { x = 0, y = 0, w = 640, h = 480 } } }
---  State.cam:snap(player.x, player.y)
---end
---function _update(dt) State.cam:update(player.x, player.y, dt) end
---function _draw() gfx.camera(State.cam.x, State.cam.y) ... end
---```
---@class Nekomata.CameraFollow
---@field x number  world x at the screen's left edge (a float)
---@field y number  world y at the screen's top edge (a float)
---@field deadzone_w number  width of the deadzone centred on the screen, in pixels
---@field deadzone_h number  height of the deadzone centred on the screen, in pixels
---@field half_life number?  seconds (0 or more) to close half the gap to the goal; 0 or nil snaps
---@field bounds Nekomata.Rect?  level rect in world pixels; nil means unbounded
---@field w number  screen width in pixels, above 0
---@field h number  screen height in pixels, above 0
local CameraFollow = {}

---@class Nekomata.CameraFollowOpts
---@field deadzone_w? number  how far the target can move across before the camera follows (default 0: always centred)
---@field deadzone_h? number  how far it can move up and down before the camera follows (default 0)
---@field half_life? number  seconds to close half the gap to the target, 0 or more (default nil: no smoothing)
---@field bounds? Nekomata.Rect  the level's rectangle in world pixels, which the camera stays in. An axis where the level is smaller than the screen stays centred
---@field w? number  screen width, above 0; default `neko.GAME_W` at construction
---@field h? number  screen height, above 0; default `neko.GAME_H` at construction

---Returns a camera follow at `0, 0`; call `snap` to start on the player.
---Raises an error naming the field when an option has the wrong type or is
---out of range (a negative `half_life`, `w` or `h` not above 0).
---@param opts? Nekomata.CameraFollowOpts
---@return Nekomata.CameraFollow
function util.camera_follow(opts) end

---Follows the target at `tx, ty`; call it in `_update` with its `dt`. Holds
---still while the target is inside the deadzone; otherwise heads for the
---nearest position that puts it back inside, closing half the gap every
---`half_life` seconds (the same however `dt` is sliced), then clamps to
---`bounds`.
---@param tx number  target world x to keep on screen
---@param ty number  target world y to keep on screen
---@param dt number  seconds, 0 or more
function CameraFollow:update(tx, ty, dt) end

---Centres on `tx, ty` at once, still kept inside `bounds`. It ignores the
---deadzone and smoothing. For spawns and teleports.
---@param tx number
---@param ty number
function CameraFollow:snap(tx, ty) end

-- ## Util: timers and cooldowns

---A countdown; call `update` in `_update` with its `dt`. It runs for
---`duration` seconds and reports the one `update` where it runs out. Keep it
---in `State` and advance it in `_update` with its `dt`, so it slows with
---slow-mo and stops during hitstop and the pause menu. It holds only plain
---fields and no callback, so it survives live reload: act on what `update`
---returns.
---```lua
---function _init() State = { spawn = util.timer(2) } end
---function _update(dt)
---  if State.spawn:update(dt) then
---    spawn_wave()
---    State.spawn:reset()
---  end
---end
---```
---@class Nekomata.Timer
---@field duration number  seconds the countdown starts from, 0 or more
---@field left number  seconds left, down to 0
---@field fired boolean  true once it has run out, until `reset`
local Timer = {}

---Returns a countdown timer of `duration` seconds, already running.
---Raises an error when `duration` isn't a number of seconds, 0 or more.
---@param duration number  seconds, 0 or more
---@return Nekomata.Timer
function util.timer(duration) end

---Counts down by `dt` seconds, and returns true on the one call where it
---runs out. It returns false before and after (until `reset`). A `dt` past
---the end isn't carried over, and steps that add up to `duration` fire on
---the last one.
---@param dt number  seconds, 0 or more
---@return boolean ran_out
function Timer:update(dt) end

---True once the timer has run out, until `reset`.
---@return boolean
function Timer:done() end

---Starts over, from `duration` seconds if given. They become the timer's
---own.
---@param duration? number  seconds, 0 or more
function Timer:reset(duration) end

---Ready until `reset`, then again `duration` seconds later; call `update` in
---`_update` with its `dt`. Keep it in `State` and advance it in `_update`
---with its `dt`. It holds only plain fields and no callback, so it survives
---live reload.
---```lua
---function _init() State = { shot = util.cooldown(0.25) } end
---function _update(dt)
---  State.shot:update(dt)
---  if input.held(input.BTN1) and State.shot:ready() then
---    shoot()
---    State.shot:reset()
---  end
---end
---```
---@class Nekomata.Cooldown
---@field duration number  seconds a `reset` cools down for, 0 or more
---@field left number  seconds until ready; 0 when ready
local Cooldown = {}

---Returns a cooldown of `duration` seconds that starts ready. Raises an
---error when `duration` isn't a number of seconds, 0 or more.
---@param duration number  seconds, 0 or more
---@return Nekomata.Cooldown
function util.cooldown(duration) end

---Counts down by `dt` seconds, and returns true on the one call where it
---expires. It returns false while it cools and while it's ready. A `dt` past
---the end isn't carried over, so the next `reset` is a full one.
---@param dt number  seconds, 0 or more
---@return boolean expired
function Cooldown:update(dt) end

---True when the cooldown has expired, or was never reset.
---@return boolean
function Cooldown:ready() end

---Starts cooling down, for `duration` seconds if given. They become the
---cooldown's own.
---@param duration? number  seconds, 0 or more
function Cooldown:reset(duration) end

-- ## Util: stepper

---Runs a fixed number of steps a second on any display; call `update` in
---`_update`. It tells a game whose rules are counted in frames how many
---steps to run in each `_update`. Keep it in `State`. It holds only plain
---fields and no callback, so it survives live reload.
---
---Read `input.pressed` in `_update` and keep the press until a step has
---used it: a frame can run no step, or several.
---```lua
---function _init() State = { clock = util.stepper(60), jump = false } end
---function _update(dt)
---  if input.pressed(input.BTN1) then State.jump = true end
---  for _ = 1, State.clock:update(dt) do
---    step()  -- uses State.jump, then sets it to false
---  end
---end
---```
---@class Nekomata.Stepper
---@field rate number  steps a second, above 0
---@field carry number  the time not yet run, in steps; can be a little below 0 or above 1
---@field progress number  how far the time is into the next step, at least 0 and below 1, for drawing between two steps
local Stepper = {}

---Returns a stepper of `rate` steps a second. Raises an error when
---`rate` isn't a finite number above 0.
---@param rate number  steps a second, above 0
---@return Nekomata.Stepper
function util.stepper(rate) end

---How many whole steps to run now, 0 or more, after `dt` more seconds. The
---rest is carried to the next call, never lost. On a display that keeps pace
---with the steps the number stays the same, though frame times vary
---slightly.
---@param dt number  seconds, 0 or more
---@return integer steps
function Stepper:update(dt) end

-- ## Util: state machines

---One state: functions that all get the owner first, each optional. `update`
---and `enter` may return a state name to change to.
---@class Nekomata.MachineState
---@field enter? fun(owner: table, from: string|nil, ...: any): string|nil  runs on entering; `from` is the previous state, nil on the first change
---@field exit? fun(owner: table, to: string)  runs on leaving, before the owner's field changes; can't change state
---@field update? fun(owner: table, ...: any): string|nil  runs from `machine:update`
---@field draw? fun(owner: table, ...: any)  runs from `machine:draw`

---States by name, shared by every owner; build it in module code, never in
---`State`. Each owner keeps only its state's name, in one
---field. Build it once in module code, never in `_init` or `State`, so a
---live reload rebuilds it and the edited states run on the next frame.
---```lua
----- player.lua
---local machine = util.state_machine({
---  grounded = {
---    update = function(p, dt)
---      if not p.on_ground then return "airborne" end
---    end,
---  },
---  airborne = {
---    enter = function(p, from) p.jumps = p.jumps + 1 end,
---    update = function(p, dt)
---      if p.on_ground then return "grounded" end
---    end,
---  },
---})
---function Player.new() local p = setmetatable({ jumps = 0 }, Player); machine:change(p, "grounded"); return p end
---function Player:update(dt) machine:update(self, dt) end
---```
---@class Nekomata.StateMachine
---@field states table<string, Nekomata.MachineState>  the states it was built from
local StateMachine = {}

---@class Nekomata.StateMachineOpts
---@field field? string  the owner's field that holds its state's name (default "state"). Give two machines on one owner different fields.

---Returns a state machine for `states`, a table of states by name. A
---state may hold only `enter`, `exit`, `update` and `draw`; any other key
---raises, so a misspelled callback is caught at once.
---@param states table<string, Nekomata.MachineState>
---@param opts? Nekomata.StateMachineOpts
---@return Nekomata.StateMachine
function util.state_machine(states, opts) end

---Runs the old state's `exit`, sets `owner.state`, then runs the new state's
---`enter` with `...`. Changing to the state it's in does nothing. A name the
---new state's `enter` returns changes again, up to 16 changes in a row.
---Raises on an unknown name, and when called from an `exit` for the same
---owner.
---@param owner table
---@param name string
---@param ... any  passed to the new state's `enter`
function StateMachine:change(owner, name, ...) end

---Runs the `update` of the owner's state; a state name it returns changes
---the state. Raises when the owner has no state yet, or one the machine
---doesn't have (a reload renamed it).
---@param owner table
---@param ... any  passed to the state's `update`, usually `dt`
function StateMachine:update(owner, ...) end

---Runs the `draw` of the owner's state.
---@param owner table
---@param ... any  passed to the state's `draw`
function StateMachine:draw(owner, ...) end

---The name of `owner`'s state, or nil before its first change.
---@param owner table
---@return string|nil
function StateMachine:current(owner) end

-- ## Engine: game and platform

---The game's size, the platform and the engine's version. The per-domain
---APIs (`gfx`, `input`) are top-level globals, not fields on this table.
---@class Nekomata
---@field GAME_W      number   game render width in pixels
---@field GAME_H      number   game render height in pixels
---@field SPRITE_SIZE integer  side length, in pixels, of one cell in `sprites.png` (drives `gfx.spr` indexing)
---@field PLATFORM    string   build target: "web" | "android" | "macos" | "linux" | "windows" | "unknown"
---@field IS_DEV      boolean  true under `nekomata dev`; false for `nekomata run` and compiled binaries
---@field IS_RELEASE  boolean  inverse of IS_DEV; true for `nekomata run` and compiled binaries
---@field VERSION     string   version of the engine that runs the game, as text: "4.4.0", or "4.4.0-dev" between releases
---@field elapsed     number   wall-clock seconds since session start; updated once per frame before _update
neko = {}

-- ## Engine: text size

---The width and height of a text in pixels, as `gfx.text_ex` draws it. It
---uses the game's font, `scale` and `spacing`. Returns two values: `width,
---height`. Available from any callback (`_init`, `_update`, `_draw`) —
---useful for pre-computing layout once in `_init` and reusing the result
---every frame.
---@param text     string   string to measure
---@param scale?   number   font-size multiplier, as in `gfx.text_ex`; defaults to `1`
---@param spacing? number   letter spacing in font pixels, as in `gfx.text_ex`; defaults to `0`
---@return integer width   pixel width
---@return integer height  pixel height (the font's line height times `scale`)
function neko.measure_text(text, scale, spacing) end

-- ## Engine: saves

---Saves a Lua table as JSON. Saves are per-game, namespaced by `game_id`
---from `_config()`. One file per game; nest your own structure inside
---(settings, run state, unlocks).
---@param t table   table to serialize. Functions, userdata and a table that contains itself raise an error; NaN and infinite numbers don't come back as numbers
function neko.save(t) end

---Reads the saved table back, or `nil` on the first run (no save file).
---Idiomatic call: `state = neko.load() or { ... defaults ... }`.
---@return table?
function neko.load() end

-- ## Engine: game data

---Reads the JSON file `data/<path>` as a Lua table. `path` is
---forward-slash-separated and relative to `data/` (e.g. `"levels/01.json"`).
---Bundled by `nekomata export`, so the same call works in dev and shipped
---builds. Live-reload-aware: editing any file under `data/` triggers a
---script reload, so top-level `local levels = neko.read_json("levels.json")`
---picks up new bytes without F5.
---@param path string  forward-slash path under `data/`, e.g. `"levels/01.json"`
---@return table
function neko.read_json(path) end

---Reads the text file `data/<path>` as a string (UTF-8). Same path rules as
---`neko.read_json` (forward slashes, under `data/`, bundled by `nekomata
---export`). Use this for plain text (dialog scripts, CSV grids, hand-rolled
---formats) and split / parse in Lua.
---@param path string  forward-slash path under `data/`, e.g. `"dialog/intro.txt"`
---@return string
function neko.read_text(path) end

---Turns a Lua table into a JSON string, with the same shape rules as
---`neko.save`. It is pretty-printed. Keys must be all strings or a dense
---`1..n` integer array; functions, userdata and a table that contains itself
---raise an error. NaN and infinite numbers become `null`.
---Useful for devtools overlays, structured logs, and any place you want JSON
---without going through the save file. Pair with `neko.read_json` for a
---read/encode story; `neko.dump` is the cycle-tolerant pretty-printer for
---ad-hoc debugging.
---@param t table   table to serialize
---@return string json  pretty-printed JSON
function neko.to_json(t) end

-- ## Engine: pause menu

---Adds a pause menu row, up to 3, or replaces one with that label; return
---`true` to keep the menu open. It goes on the menu's first page, between
---Continue and Settings. Up to 3 items can be registered; calls past the cap
---raise a Lua error. Registering a label that already exists replaces that
---row's callback and keeps its position, so calling this again (for example
---on every live reload) never adds a duplicate. Items auto-clear before each
---`_init` re-run so registrations in `_init` start fresh every reset.
---
---The callback fires when the player picks the row. The menu closes
---after the callback returns; return Lua `true` to keep it open
---(useful for toggles like "Mute").
---@param label string    label drawn on the row
---@param callback fun(): boolean?  called on selection; return true to keep the menu open
function neko.menu_item(label, callback) end

---Removes every row that `neko.menu_item` added. Rarely needed in practice:
---items auto-clear on `_init` re-run. Call manually if you want to swap the
---registered items mid-game.
function neko.clear_menu_items() end

-- ## Engine: window

---Flips fullscreen and returns the new state, true or false. The choice is
---saved in `settings.json`. Same effect as the pause-menu Fullscreen row and
---the Alt+Enter shortcut, so all three paths stay in sync. The actual window
---flip happens at the next frame start; this call's return value reflects
---the new state immediately so `if neko.toggle_fullscreen() then ... end`
---reads naturally.
---@return boolean fullscreen  true if fullscreen is now on
function neko.toggle_fullscreen() end

---True when the window is fullscreen. Useful for rendering a "Fullscreen:
---On/Off" row in a custom settings menu.
---@return boolean
function neko.is_fullscreen() end

---Ends the game; on web the picture only stops on its last frame. Intended
---for custom in-game menus. On web the internal flag still flips but the
---emscripten main loop owns lifetime, so the canvas freezes on the last
---frame rather than tearing down the page; gate with `neko.PLATFORM ==
---"web"` if your menu shouldn't offer a quit option there.
function neko.quit() end

-- ## Engine: debugging

---Turns any Lua value into readable text, for `print` or `gfx.text`. Tables
---are recursed with sorted keys; arrays render in order; cycles render as
---`<cycle>`; non-serializable values (functions, userdata, threads) render
---as placeholders. Pair with `print(neko.dump(state))` for terminal
---debugging or feed the result into `gfx.text` to draw it on screen.
---@param v any  the value to inspect
---@return string pretty  human-readable Lua-ish source for `v`
function neko.dump(v) end

---Named values shown live in the debug overlay. The backtick key
---toggles the overlay, which shows the frame rate and, in dev mode
---only, one row per key in the order each key was first set. Rows
---clear on reset (F5) and survive live reload.
---@class Nekomata.Debug
neko.debug = {}

---Shows a row on the debug overlay, in dev mode only. `value` is turned into
---text the same way `gfx.text` does it, so numbers, booleans and nil need no
---`tostring`. Works in shipped games too; the rows just aren't drawn there.
---@param key string
---@param value any
function neko.debug.set(key, value) end

---The text of a row, or nil if it was never set.
---@param key string
---@return string?
function neko.debug.get(key) end

-- ## Connections

---WebSocket connections to a server; they need `network = true` in
---`_config`. They are outgoing links, on every platform.
---@class Nekomata.Net
net = {}

---@class Nekomata.ConnectOpts
---@field protocols? string[]  subprotocols to offer the server, most wanted first

---Starts connecting to a `ws://` or `wss://` URL and returns the connection
---at once. A failure to connect arrives as events, never as a Lua error.
---Raises an error for an invalid URL, a malformed or repeated subprotocol, a
---URL and subprotocols over 8192 bytes together, a game without network
---access, a ninth connection while 8 are open, and one more while 64 still
---run in the background, those already closed included. One that hasn't
---opened after 30 seconds fails. `nekomata check` never touches the network:
---there, the connection gives `error`, then `close`.
---@param url string
---@param opts? Nekomata.ConnectOpts
---@return Nekomata.Connection
function net.connect(url, opts) end

---A connection, from `net.connect`. It stays open through live reloads and
---pauses; a reset closes it. Dropping the last reference closes it once Lua
---collects it.
---@class Nekomata.Connection
---@field status "connecting"|"open"|"closing"|"closed"  `"connecting"`, `"open"`, `"closing"` or `"closed"`; read-only. May be ahead of the events: `"closed"` while messages that came before the close wait to be read
local Connection = {}

---Goes over the new events, oldest first: `for e in conn:events() do ...
---end`. They are the open, message, close and error events that arrived
---since they were last read; each is taken off the queue. Read them every
---frame: the connection fails when more than 1024 events or 16 MiB of
---messages wait.
---@return fun(): Nekomata.ConnectionEvent?
function Connection:events() end

---Sends text; true if queued, false if the connection isn't open. It is
---queued without blocking. Raises an error if `s` isn't valid UTF-8. The
---connection fails when more than 16 MiB wait to go out.
---@param s string
---@return boolean queued  false if the connection isn't open, or just failed
function Connection:send(s) end

---Sends bytes; true if queued, false if the connection isn't open. They are
---queued without blocking. `s` holds any bytes. The connection fails when
---more than 16 MiB wait to go out.
---@param s string
---@return boolean queued  false if the connection isn't open, or just failed
function Connection:send_binary(s) end

---Closes the connection, after sending what is queued. Its `close` event
---comes once the server answers, or 2 seconds after the server last took
---some of what was queued. One still connecting closes at once. Does nothing
---if it's already closing or closed.
---@param code? integer  1000 (a normal close) or 3000 to 4999; any other raises an error
---@param reason? string  at most 123 bytes of UTF-8; without a code, sent with 1000
function Connection:close(code, reason) end

-- ## Connections: events

---@alias Nekomata.ConnectionEvent
---| Nekomata.OpenEvent
---| Nekomata.MessageEvent
---| Nekomata.CloseEvent
---| Nekomata.ErrorEvent

---The connection is ready to send.
---@class Nekomata.OpenEvent
---@field type "open"  always `"open"`

---A message arrived.
---@class Nekomata.MessageEvent
---@field type "message"  always `"message"`
---@field data string  the text, or the bytes
---@field binary boolean  true = a binary message, false = text

---The connection ended. Always its last event.
---@class Nekomata.CloseEvent
---@field type "close"  always `"close"`
---@field code integer?  the code the server sent, or nil if it sent none. On desktop and Android, one the protocol doesn't allow (such as 2000) arrives as 1002 with the reason `"Protocol violation"`
---@field reason string  the reason the server sent, or `""`
---@field clean boolean  true = both sides closed it; false = it failed, was lost, or never opened

---The connection failed. A `close` event always follows.
---@class Nekomata.ErrorEvent
---@field type "error"  always `"error"`
---@field message string  what went wrong

-- ## Bit operations

---LuaJIT's bit operations, only in games that declare `lua_vm = "luajit"`.
---They are there on both Lua VMs (native on LuaJIT, the engine's own on Lua
---5.5, same results). Every operation works on 32-bit integers and returns a
---signed 32-bit result. A `lua55` game has no `bit`; it uses Lua 5.5's `&`,
---`|`, `~`, `<<`, `>>` operators instead.
bit = {}

---Bitwise and of every argument.
---@param x number
---@param ... number
---@return integer
function bit.band(x, ...) end

---Bitwise or of every argument.
---@param x number
---@param ... number
---@return integer
function bit.bor(x, ...) end

---Bitwise xor of every argument.
---@param x number
---@param ... number
---@return integer
function bit.bxor(x, ...) end

---Bitwise not.
---@param x number
---@return integer
function bit.bnot(x) end

---Logical left shift by `n` (only the low 5 bits of `n` count).
---@param x number
---@param n number
---@return integer
function bit.lshift(x, n) end

---Logical right shift by `n` (only the low 5 bits of `n` count).
---@param x number
---@param n number
---@return integer
function bit.rshift(x, n) end

---Arithmetic right shift by `n` (keeps the sign bit).
---@param x number
---@param n number
---@return integer
function bit.arshift(x, n) end

---Rotates left by `n` bits.
---@param x number
---@param n number
---@return integer
function bit.rol(x, n) end

---Rotates right by `n` bits.
---@param x number
---@param n number
---@return integer
function bit.ror(x, n) end

---Normalizes `x` to a signed 32-bit integer (wraps modulo 2^32).
---@param x number
---@return integer
function bit.tobit(x) end

---`x` as a hex string of `n` digits (default 8); negative `n` gives
---uppercase digits.
---@param x number
---@param n? integer
---@return string
function bit.tohex(x, n) end

---Swaps the byte order of a 32-bit value.
---@param x number
---@return integer
function bit.bswap(x) end

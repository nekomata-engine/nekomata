# The game loop and `_config`

Nekomata calls a few functions that your game defines, and does the rest itself: the
window, the pause menu, loading files. This chapter is about those functions, the
game's settings, and what Nekomata adds to Lua.

```lua
function _config()
  return { name = "Snake", game_id = "com.example.snake" }
end

function _init()
  State = { x = 0 }
end

function _update(dt)
  State.x = (State.x + 60 * dt) % neko.GAME_W -- 60 pixels per second
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(State.x, 82, 16, 16, gfx.COLOR_YELLOW)
end
```

Define these as globals. Each one is optional:

- `_init()` runs once at the start, and again on [Reset](live-reload.md#reset). Set
  up `State` here, and any other global that lasts longer than a frame.
- `_update(dt)` runs each frame, before `_draw`. `dt` is the time since the last
  frame, in seconds. Multiply speeds by it, so that the game runs at the same speed
  at any frame rate.
- `_draw(dt)` runs each frame, after `_update`, with the same `dt`.
- `_config()` runs once, before the window opens. It returns a table with the game's
  settings.

## `_config`

Every setting is optional. `_config()` is read once, at the start. An edit to it
changes no setting on save or on [Reset](live-reload.md#reset): restart the game to
see it. A reset that finds a changed setting names it in the console.

The [cheatsheet](cheatsheet.md) has all of them in one list.

### The game and its window

- `name`: the name players see, in the window's title bar and as the name of the
  macOS app (`Sprite Example.app`, and `CFBundleName` and `CFBundleDisplayName` in
  its Info.plist). `nekomata export` also names its zips and the Linux and Windows
  programs after it, in lowercase ASCII with dashes. The default is the name of the
  project's folder (`my_game/main.lua` gives "my_game"), or "Nekomata" when there is
  no path.
- `pixel_perfect` (default `false`): `true` draws the game at whole-number scales
  only (1×, 2×, 3×, ...), with black bars in the space left over. A game larger than
  the window is made smaller to fit it, at any scale. `false` always uses any scale
  that fits the window. It keeps the game's proportions, so bars only appear on
  the axis with extra room. `false` still looks good: at common fullscreen
  resolutions (720p, 1080p, 4K), a 320×180 game lands on a whole number anyway.
- `game_id`: a reverse-DNS name such as `com.example.snake`. It keeps the game's save
  data apart from other games', and is its macOS bundle identifier and its Android
  package name (see [Android](android.md)). `neko.save` and `neko.load` need it. A
  game that saves nothing can leave it out.
- `icon` (default: the Nekomata icon): the sprite to use as the game's icon, by its
  number in `sprites.png`, as in `gfx.spr`. It is the window's icon on Linux and
  Windows. `nekomata export` also makes the macOS app's icon from it, which the Dock
  and Finder show, and the Android launcher icon.
- `game_width` (default `320`) and `game_height` (default `180`): the size of the
  game's screen, in pixels. See
  [Another resolution](#another-resolution).
- `sprite_size` (default `16`): the side of one sprite in `sprites.png`, in pixels.
  `gfx.spr`, the sheet editor's grid and `icon` go by it, and `neko.SPRITE_SIZE`
  holds it. The width and height of `sprites.png` must be multiples of it. If they
  aren't, the window gets the default icon. How large the sheet can be is in
  [Limits](#limits).
- `initial_fullscreen` (default `false`): `true` starts the game in fullscreen the
  first time a player runs it. Once the player switches fullscreen on or off, their
  choice counts.

### Running and pausing

- `pause_menu` (default `true`): `false` turns the built-in pause menu off, so that
  the game can have its own. The [pause keys](debugging.md#shortcuts) (Esc, P, Enter,
  a gamepad's Start, Android's Back) then go to the game. Build the menu with
  `neko.toggle_fullscreen`, `neko.quit` and the `input.key_*` functions. You also
  lose what is inside the built-in menu: the screens that remap the keyboard and the
  gamepad, the Input Tester, moving through it with a gamepad, and the rows added
  with `neko.menu_item`. This suits prototypes played with the keyboard.
- `pause_on_focus_lost` (default `true`): the game pauses while another window is in
  front, and goes on when the player returns. No menu shows. `_update` stops, `_draw`
  keeps running so that the picture stays, and on desktop the audio keeps playing.
  Set it to `false` for a game that should run in the background, such as an idle
  game. Whatever you set, the gamepad is ignored while another window is in front,
  and on the web the audio stops while the browser tab is hidden.
- `max_fps` (default `60`): the most frames per second the game runs, a positive
  whole number such as `30` or `120`. You can't turn the limit off. `dt` is still the
  real time of a frame, so the game's speed doesn't change with it. See
  [Frame rate](#frame-rate).
- `network` (default `false`): `true` lets the game open
  [connections](connections.md). Without it, `net.connect` raises an error. An
  Android export asks for the internet permission only when it's `true`.

### Input

- `default_keys` and `default_pad`: the keys and gamepad buttons players start with,
  before they remap anything. See [Default bindings](input.md#default-bindings).
- `action_names`: what your game calls its actions in the pause menu's input screens,
  which then show only the ones you name. See [Action names](input.md#action-names).
- `touch_buttons` and `touch_stick`: buttons and sticks on a touch screen. See
  [Touch buttons and sticks](#touch-buttons-and-sticks).

### Exporting and Lua

- `android_version_code` (default `1`): a whole number from 1 to 2100000000. Raise it
  for every release, so that Android installs the new APK as an update.
- `android_version_name` (default `"1.0"`): the version players see on Android.
- `orientation` (default `"landscape"`): how the screen turns on Android.
  `"landscape"` allows both landscape directions, `"portrait"` stays upright, and
  `"sensor"` turns whichever way the phone is held.
- `lua_vm` (default `"lua55"`): the Lua that runs the game, `"lua55"` or `"luajit"`.
  See [Writing a `luajit` game](#writing-a-luajit-game).
- `export_exclude`: a list of files and folders that `nekomata export` leaves out of
  the game, such as `{ "tests", "tests.lua" }`. See
  [Leaving files out](export.md#leaving-files-out).

### When a value is wrong

A wrong value in `initial_fullscreen`, `pause_on_focus_lost`, `network` (each must be
`true` or `false`), `max_fps`, `lua_vm` or one of the three Android settings is
reported as an error, and the game runs with the default. A wrong Android setting also
stops an Android export until you fix it.

## Touch buttons and sticks

`touch_buttons` in `_config` shows buttons on the screen for players on a phone or
tablet. It is a list of the actions they press, any of the 13:

```lua
function _config()
  return {
    name = "Snake",
    touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 },
  }
end
```

The game reads them like a gamepad's buttons, with `input.held`, `input.pressed` and
`input.released`. An entry that isn't an action is reported and skipped, and one that
is there twice counts once.

**Where they are.** The directions are a d-pad at the bottom left. `BTN1` to `BTN4`
are a diamond at the bottom right: `BTN1` at the bottom, `BTN2` right, `BTN3` at the
top, `BTN4` left. `L1` and `R1` are in the top corners, with `L2` and `R2` just
inside them. A pause button is at the top centre, unless `pause_menu` is `false`, and
`SELECT` is left of it. Their size follows the short side of the window, so they are as
large under a thumb at every [resolution](#another-resolution).

**When they show.** On Android, and in a browser on a phone or tablet, from the first
frame. In any other browser, also on a laptop with a touch screen, they show from the
first touch and then stay. A desktop build never shows them.
`input.touch_overlay_visible()` tells the game whether they show.

**What a finger does.** A finger that lands on a button belongs to the buttons until
it lifts. As it slides, it presses whichever button it's over. It's not in
`input.touch`, and doesn't press the mouse.

**How they look.** An image named `touch_<ACTION>`, such as `images/touch_BTN1.png`,
replaces that button's look, stretched to its size. `touch_PAUSE` is the pause
button's.

### Sticks

`touch_stick` in `_config` adds analog sticks: `"left"` for moving, `"right"` for
aiming, or `"both"`. `true` means `"right"`, and `false` is the default. Any other
value is reported and adds no stick. With a stick, `touch_buttons` is optional: the
stick and the pause button show without it.

- The left stick is `input.stick(1)`, for a gentle turn or a slow walk. It also holds
  `input.LEFT`, `RIGHT`, `UP` and `DOWN`, as a gamepad's left stick does, so it works
  in a game that only reads those. It takes the place of the d-pad: directions in
  `touch_buttons` get no button.
- The right stick is `input.stick(2)`.
- A finger that lands in a stick's half of the screen, off every button, becomes that
  stick's centre. Dragging it reads as `x, y` from -1 to 1, with the same radial
  deadzone as a gamepad. The stick is at its full tilt about an eighth of the
  window's short side away. Past that, the centre stays where it is.
- A ring and a knob show under the finger. Images named `touch_STICK` and
  `touch_KNOB` replace them. While no finger holds the left stick, it shows faintly
  where the d-pad would be.
- One finger holds a stick at a time. That finger isn't in `input.touch`, doesn't move
  the mouse, and presses no button as it slides. When it lifts, the stick is back at
  `0, 0`.
- The buttons keep their places, and win over a stick where they are in its half.
- While a finger holds a stick, the stick wins over a gamepad's and the keyboard's,
  whatever `input.last_source()` says. The source doesn't change.
- While the pause menu is open, the sticks are at rest and none starts. A finger that
  held one when the menu opened stays out of `input.touch` until it lifts. Without a
  d-pad, the player taps the menu's rows.

## Window sizing and scaling

You don't have to think about the window's size: the game is scaled to it. The window
opens at the largest whole-number scale that fits in about two-thirds of the display.
A 320x180 game opens at 4x, 1280x720, on a 1080p display. A game that
doesn't fit the display opens maximized, and is made smaller to fit the window. Players can resize the window, and switch fullscreen with
Alt+Enter or in the pause menu.

At the start, the first of these that applies decides about fullscreen: the
`--fullscreen` flag, the player's saved choice, `initial_fullscreen`.

With [`pixel_perfect`](#_config) on, the game keeps a whole-number scale at every
window size. On Windows and Linux, Nekomata turns off the system's high-DPI mode and
scales in real pixels. So whole-number scales land on whole pixels at a display
scaling of 125% or 150% too.

### Another resolution

A game can have any resolution from about 320x180 up to 3840x2160 (4K), and the same
sizes turned upright, such as 1080x1920. On a smaller screen, the pause menu may not
fit.

**What the engine draws grows with the resolution.** Up to 640 pixels on each side, the
pause menu and the debug overlay have their normal size. In a larger game they are
drawn 2, 3 or more times as large, always a whole number, so that they take as much of
the screen as in a 320x180 game: 4 times at 1280x720, 6 at 1920x1080 and 12 at
3840x2160. Script errors grow too.

**What your game draws doesn't.** A sprite of 16 pixels and the built-in font, with its
letters of 5x7, are tiny in a 1920x1080 game. Draw them larger with
[`gfx.sspr_ex`](graphics.md#sprites) and [`gfx.text_ex`](graphics.md#large-text).

A large game asks more of the graphics card: 1920x1080 has 36 times the pixels of
320x180. Try it on the slowest machine you want to support.

On the web, the canvas covers the page and the game is scaled inside it, as in a
window. So any resolution works with the default page, also in an itch.io frame of any
size, with no `--web-shell`. On a page of your own, the canvas follows the size its
CSS gives it.

## Lua API

[View the Lua 5.5 docs for the whole language.](https://www.lua.org/manual/5.5/)

Nekomata's functions are in lowercase tables: `gfx`, `effect`, `anim`, `music`,
`synth`, `song`, `input`, `util`, `neko` and `net`. They aim to be simple, clearly
named, and to take their arguments in a fixed order.

This manual writes Lua in one style:

- Two spaces of indent.
- `snake_case` for locals, functions and table fields.
- `SCREAMING_SNAKE_CASE` for constants at the top of a file, such as
  `local TICK = 0.12`.
- `Capitalized` for globals that last longer than a frame. The game's state is in
  `State`, set in `_init`. A module kept as a global is `Player = require("player")`.

A lowercase global is marked in your code editor as a missing `local`. See
[Catching stray globals](live-reload.md#catching-stray-globals).

## Compound assignment operators

Nekomata adds these to Lua, by rewriting each `.lua` file before it runs:

| operator | rewrite     |
| -------- | ----------- |
| `+=`     | `x = x + y` |
| `-=`     | `x = x - y` |
| `*=`     | `x = x * y` |
| `/=`     | `x = x / y` |
| `%=`     | `x = x % y` |

```lua
State.score = 0
State.score += 1
```

- They work only on a line of their own. `if cond then x += 1 end` isn't rewritten:
  write `x = x + 1` there.
- The left side is written twice, so `t[f()] += 1` calls `f()` twice.

The `.luarc.json` that `nekomata init` writes tells lua-language-server about them, so
that it doesn't mark them as errors.

## Indexing

Lists start at 1, as in Lua itself. `gfx.spr(1, ...)` draws the top-left sprite.

Palette colors start at 1 too: `gfx.COLOR_BLACK` is `1` and `gfx.COLOR_RED` is `9`,
one more than in Pico-8. So a color's number is also its place in a Lua list. `0` is
`gfx.COLOR_TRUE_WHITE`. A number below `0`, or above the last color of the palette,
draws in magenta, so that you notice it.

## Randomness

Use Lua's `math.random`. It gives other numbers on each run, with nothing to set up.

```lua
local n = math.random(1, 100) -- a whole number from 1 to 100
local f = math.random()       -- a number from 0 up to, but not including, 1
```

For the same numbers on each run, as for replays, tests or levels that repeat, call
`math.randomseed(n)` in `_init`. See
[`examples/rng.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/rng.lua)
for a small demo.

## Writing a `luajit` game

`lua_vm = "luajit"` in `_config` runs the game on LuaJIT, a faster Lua, on Linux x64
and Windows x64. On every other platform (macOS, Linux ARM64, web, Android) the game
runs on Lua 5.5, so it has to run unchanged on both. What LuaJIT gains is in
[How much fits in a frame](debugging.md#how-much-fits-in-a-frame).

`nekomata run` and `nekomata dev` start the game with a second program,
`nekomata-jit`, with the same arguments and live reload. The first time, `nekomata`
downloads the one that matches its version and verifies it. It stops with an error if
it can't. A changed `lua_vm` applies when you restart the game, and the console says
so.

**The language.** Use Lua 5.1 syntax plus `goto`, which both know. These work on only
one of the two:

- In Lua 5.5: integer division (`//`), the bitwise operators (`&`, `|`, `~`, `<<`,
  `>>`) and `<const>`. Use `math.floor(a / b)` and `bit.*` instead.
- In LuaJIT: number suffixes (`LL`, `ULL`, `i`), `0b` numbers and names with letters
  outside ASCII.

`nekomata dev` reports any of them, outside strings and comments, as an error with the
file and line, on every platform. `nekomata export` refuses the game until it's fixed.

**The standard library** is the same on both:

- `bit` is LuaJIT's [BitOp](https://bitop.luajit.org/api.html) library on both
  VMs. Every operation works on 32-bit integers and returns a signed 32-bit result, so
  `bit.lshift(1, 31) == -2147483648` on both. `require("bit")` returns it too.
  A `lua55` game has no `bit`.
  - `bit.band(x, ...)`, `bit.bor(x, ...)`, `bit.bxor(x, ...)`: and, or, and exclusive or
    of all arguments. `bit.bnot(x)`: not.
  - `bit.lshift(x, n)`, `bit.rshift(x, n)`: shift by `n` bits. `bit.arshift(x, n)`: shift
    right and keep the sign.
  - `bit.rol(x, n)`, `bit.ror(x, n)`: rotate left or right by `n` bits.
  - `bit.tobit(x)`: `x` as a signed 32-bit integer. `bit.bswap(x)`: `x` with its bytes in
    the opposite order. `bit.tohex(x, n?)`: `x` as text in base 16, with `n` digits
    (default 8).
- `table.unpack` is there. Use it instead of `unpack`.
- `unpack`, `setfenv`, `jit` and `ffi` are gone, and `require("ffi")` fails, because
  only one of the two has them. LuaJIT's modules `table.new`, `table.clear` and
  `string.buffer` can't be required either.

**What only an export finds.** LuaJIT accepts two things that Lua 5.5 refuses when it
loads the file:

- Assigning to the variable of a `for` loop, as in `for i = 1, n do i = i + 1 end`
  (`attempt to assign to const variable 'i'`). Copy it to a local first:
  `local j = i`.
- The same label again in a nested block, such as `::skip::` inside a block that
  already sees a `::skip::`.

Such a game would run on your computer and fail on the web. So `nekomata export` first
compiles every `.lua` file of a `luajit` game on Lua 5.5, and stops with the file and
line if one fails. Export with `nekomata`: `nekomata-jit` can't do this check. For each
target where the game runs on Lua 5.5, export prints a line that says so.

**When `_config` can't be read.** Nekomata reads `_config()` once before the game
starts, to find `lua_vm`. If a file doesn't load or `_config()` raises an error, the
game runs on `"lua55"` and shows the error with its file and line. `nekomata export`
stops until it's fixed.

## Limits

### Size of `sprites.png`

Keep `sprites.png` within **8192 pixels on each side**. A graphics card can't load a
larger picture than its limit: usually 16384 on desktop, but often 8192 or less on the
web and on older hardware. Sprites past the limit draw as black squares, with no error.
Nekomata logs a warning when it loads a sheet that is too large. If you have hundreds
of frames, put them in many rows, not in one very wide row.

### Frame rate

- On a phone with a 120 Hz screen, a game runs at 60 unless `max_fps` asks for more.
- On the web, the game runs a frame on some of the display's refreshes and skips the
  others, so that the average is `max_fps`. A 60 Hz or 120 Hz display at 60 is smooth.
  When the display's rate isn't a multiple of `max_fps`, such as a 144 Hz monitor at
  60, frames stay for an uneven number of refreshes. That is a slight judder.
- A display or browser slower than `max_fps` runs at its own rate.

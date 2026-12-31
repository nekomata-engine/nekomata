# The game loop and `_config`

Define any of these as globals for Nekomata to call them:

- `_init()` — once at start, and on [Reset](live-reload.md#reset). Initialize `State` (and any
  other cross-frame globals) here.
- `_update(dt)` — each frame, before draw. `dt` is seconds since last frame.
- `_draw(dt)` — each frame, after update. `dt` same as above.
- `_config()` — optional. Called **once at startup, before the window opens**;
  must return a config table.

## `_config`

Supported fields:

- `name`: display name. Drives the window title bar, the macOS `.app` bundle
  directory (`Sprite Example.app`), the Info.plist `CFBundleName` /
  `CFBundleDisplayName`, and (after slugging to ASCII kebab-case) the archive
  filenames + Linux/Windows binary names produced by `nekomata export`. Defaults to
  the project directory name (`examples/spr/main.lua` → "spr"); falls back to
  "Nekomata" if no path is available.
- `pixel_perfect` (default `false`): when `true`, the game renders at integer
  scale multiples only (1×, 2×, 3×, ...) with black letterbox bars filling any
  leftover window space. When `false`, the game scales at any factor that fits
  the window while preserving the game's aspect ratio, so bars only appear on
  the axis with extra room, never distorting the image. The default is `false`
  because at common fullscreen resolutions (720p, 1080p, 4K) the game's 320×180
  native size lands on an integer multiple anyway, and it still looks good in
  windowed mode.
- `game_id`: reverse-DNS string like `com.example.snake`, namespaces
  save data and the macOS bundle identifier, and is the Android package name
  (see [Android](android.md)). Required for `neko.save` / `neko.load`; optional
  for a game that never persists anything.
- `icon`: 1-based tile index into `sprites.png`, same indexing as `gfx.spr`.
  The tile is the game window's icon on Linux and Windows. `nekomata export
  --target macos` scales it up into `Resources/AppIcon.icns` inside the `.app`,
  which the Dock and Finder show, and `nekomata export --target android` makes
  it the launcher icon. Optional, defaults to the built-in Nekomata icon.
- `sprite_size` (default `16`): side length, in pixels, of one cell in
  `sprites.png`. Drives `gfx.spr` indexing, the sheet editor's grid, and the
  window-icon slicer. Your `sprites.png` must use a multiple of this value on
  both axes; the window icon falls back to the default when the layout doesn't
  fit. The value also flows into `neko.SPRITE_SIZE` so Lua code can read the
  active cell size. Optional.

  Keep `sprites.png` within **8192px on each axis**. GPUs cap texture dimensions
  (usually 16384 on desktop, but often 8192 or less on web and older hardware);
  a sheet past the limit uploads clamped, so any sprite sourced beyond it
  renders as a black square with no error. If you have hundreds of frames, lay
  them out as a grid of rows rather than one very wide row. Nekomata logs a
  warning at load when a sheet is too large.
- `game_width` (default `320`) and `game_height` (default `180`): override the
  game's render resolution. The internal render target is sized to these
  dimensions; the window upscales to fit, preserving aspect ratio. Tested range
  is roughly 320x180 to 640x360. Outside that, the pause-menu and tools UI are
  pixel-fixed and may overflow at very small sizes or look sparse at very large
  ones. Sprite size (`neko.SPRITE_SIZE`, 16) and the bundled font (5x7) don't
  scale with the resolution, so a 1280x720 game has tiny sprites and tiny text
  relative to the screen. On the web the canvas covers the page and the engine
  letterboxes the game inside it, as in a native window, so non-16:9 /
  non-default games ship correctly with the default shell (no `--web-shell`
  needed) and embed cleanly in itch at any iframe size. A custom shell's canvas
  gets a backing store that follows whatever box its CSS gives the canvas.
  Optional.
- `pause_menu` (default `true`): when `true`, the engine intercepts the
  [pause keys](debugging.md#shortcuts) (Esc / P / Enter / gamepad Start / Android's Back)
  to open the
  built-in pause overlay. Set to `false` and
  those keys flow through to user code so the game can roll its own menu with
  `neko.menu_item`, `neko.toggle_fullscreen`, `neko.quit`, and the
  `input.key_*` APIs. Disabling also turns off the keyboard remap UI, the Input
  Tester, and gamepad-driven menu nav (sub-views of the same overlay), and
  `neko.menu_item` registrations no longer render. Suitable for keyboard-driven
  prototypes. Optional.
- `initial_fullscreen` (default `false`): when `true`, the game launches
  fullscreen on a player's first run. Only the default: once the player toggles
  fullscreen, their saved choice wins on later launches. Optional.
- `pause_on_focus_lost` (default `true`): when `true`, the game pauses while
  its window is unfocused and resumes when focus returns. The pause is silent
  (no pause menu): `_update` stops, `_draw` keeps running so the last frame
  stays on screen, and desktop audio keeps playing. The gamepad is ignored
  while the window is unfocused whatever this field says.
  Set to `false` for games that should keep running in the background, such as
  idle games. Must be a boolean; any other type is reported as an error and the
  default is kept. On the web, audio is also suspended while the browser tab is
  hidden and resumes when the player returns, whatever this field says.
  Optional.
- `network` (default `false`): network access. Set it to `true` to open
  [connections](connections.md) with `net.connect`, which raises an error without it. An
  Android export asks for the internet permission only when it's `true`.
  Must be a boolean; any other type is reported as an error and the default is
  kept. Optional.
- `max_fps` (default `60`): the frame cap, the most frames per second the game
  runs. A positive whole number, e.g. `30` or `120`; there is no uncapped value.
  It replaces the old fixed 60 on desktop, and on Android a 120 Hz phone now
  runs at 60 unless the game asks for more. `dt` stays the real frame time, so
  game speed doesn't depend on the cap. Any other value is reported as an error
  and the default is kept. On the web, the game runs a frame on some of the
  browser's display refreshes and skips the rest, keeping the average at the
  cap. Where the refresh rate isn't a multiple of the cap (a 144 Hz monitor at
  60), frames stay on screen for an uneven number of refreshes, which is a
  slight judder; a 60 Hz or 120 Hz display at 60 is smooth. A display or
  browser slower than the cap runs at its own rate. Optional.
- `default_keys` and `default_pad` (default none): the keys and gamepad buttons
  your players start with, before they remap anything. See
  [Default bindings](input.md#default-bindings). Optional.
- `action_names` (default none): what your game calls its actions in the pause
  menu's input screens, which then show only the ones you name. See
  [Action names](input.md#action-names). Optional.
- `touch_buttons` (default none): a list of input actions, e.g.
  `{ input.LEFT, input.RIGHT, input.BTN1 }`, to show as on-screen buttons for
  touch players. Any of the 13 input actions: the d-pad sits bottom-left, the
  `BTN1`–`BTN4` face diamond bottom-right (`BTN1` south, `BTN2` east, `BTN3`
  north, `BTN4` west), `L1`/`R1` in the top corners with `L2`/`R2` just inside
  them, and `SELECT` left of the pause button, all sized from the window's
  short side. On Android, and in a browser whose main pointer is a finger (a
  phone or tablet), the overlay shows from the first frame. In any other
  browser, a laptop with a touch screen included, it stays hidden until the
  first touch, then stays for the run. Native desktop never shows it.
  `input.touch_overlay_visible()` tells the game whether it shows. A button
  press reads through `input.held` / `pressed` / `released` like a gamepad
  press. A finger that lands on a button belongs to the overlay until it lifts:
  it's absent from `input.touch` and doesn't press the mouse, and as it slides it
  presses whichever button it's over. An image named `touch_<ACTION>` (e.g.
  `images/touch_BTN1.png`) replaces that button's default look, stretched to its
  rectangle. A bad entry is reported and skipped; duplicates are ignored. For a
  stick in place of the d-pad, see `touch_stick` below. Optional.
- `touch_stick` (default `false`): adds analog sticks to the touch overlay.
  `"left"` is a stick for moving, `"right"` one for aiming, and `"both"` gives
  both, for a twin-stick game. `true` means `"right"`. Optional.
  - The left stick feeds `input.stick(1)`, for a gentle turn or a slow walk. It
    also holds `input.LEFT`, `RIGHT`, `UP` and `DOWN`, as a gamepad's left stick
    does, so it works in a game that only reads those. It takes the place of the
    d-pad: directions listed in `touch_buttons` get no button.
  - The right stick feeds `input.stick(2)`.
  - A finger that lands in a stick's half of the screen, off every button,
    becomes that stick's centre. Dragging it reads as `x, y` in `-1..1`, through
    the same radial deadzone as a pad, at full tilt about an eighth of the
    window's short side away. Past that, the centre stays where it is.
  - A ring and knob show under the finger, skinnable with images named
    `touch_STICK` and `touch_KNOB`. The left stick also shows faintly where the
    d-pad would be while no finger holds it.
  - One finger holds a stick at a time. It's absent from `input.touch` and the
    mouse, presses no button as it slides, and lets the stick rest at `0, 0`
    when it lifts. The buttons in `touch_buttons` keep their places and win
    where they sit in a stick's half.
  - While a finger holds a stick, it wins over a pad's or the keyboard's,
    whatever `input.last_source()` says, and the source doesn't change.
  - While the pause menu is open the sticks don't start and rest, and a finger
    that held one when the menu opened stays out of `input.touch` until it
    lifts. The player taps the menu's rows.
  - With a stick, the overlay (and its pause button) appears even with no
    `touch_buttons`.
- `android_version_code` (default `1`) and `android_version_name` (default
  `"1.0"`): the version an Android export carries. The code is a whole number
  from 1 to 2100000000 that must go up with every release, so Android installs
  the new APK as an update; the name is the version players see. A bad value is
  reported and the game runs with the default, but an Android export stops
  until it's fixed. Optional.
- `orientation` (default `"landscape"`): which way the screen faces on Android.
  `"landscape"` follows the sensor between both landscape directions,
  `"portrait"` stays upright, and `"sensor"` turns whichever way the phone is
  held. Any other value is reported and the game runs landscape, but an Android
  export stops until it's fixed. Optional.
- `lua_vm` (default `"lua55"`): the Lua VM the game runs on. `"luajit"` opts
  into LuaJIT on Linux x64 and Windows x64: `nekomata run` and `nekomata dev`
  hand the game to `nekomata-jit` (same arguments; live reload works as
  usual). The first time, `nekomata` downloads and verifies the `nekomata-jit`
  that matches its version, as `nekomata export` does with its templates, and
  stops with an error if it can't. On every other platform (macOS, Linux
  ARM64, web, Android) a `luajit` game runs on Lua 5.5, so it has to run
  unchanged on both VMs. Any other value is
  reported and the game runs on `"lua55"`. Optional. `_config()` is read
  once before the game starts to find `lua_vm`. If that read fails (a file
  doesn't load, or `_config()` raises an error), the game runs on `"lua55"`
  and shows the error with its file and line, and `nekomata export` stops
  until it's fixed. A changed `lua_vm` applies when you restart the game, not
  on live reload or reset (the console says so). The Lua a `luajit` game
  can use, and what `nekomata dev` and `nekomata export` check, is in
  [Writing a `luajit` game](#writing-a-luajit-game).
- `export_exclude` (default none): a list of files and folders that
  `nekomata export` leaves out of the game, such as
  `{ "tests", "tests.lua" }`. See
  [Leaving Files Out](export.md#leaving-files-out). Optional.

```lua
function _config()
  return {
    name = "Snake",
    pixel_perfect = true,
    game_id = "com.example.snake",
    icon = 1,
    -- game_width = 480,   -- optional; default 320
    -- game_height = 270,  -- optional; default 180
    -- sprite_size = 32,   -- optional; default 16
    -- pause_menu = false, -- optional; default true
    -- initial_fullscreen = true, -- optional; default false
    -- pause_on_focus_lost = false, -- optional; default true
    -- network = true,     -- optional; default false
    -- max_fps = 30,       -- optional; default 60
    -- default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "J" },    -- optional
    -- default_pad = { L2 = "R2", R2 = "L2" },                  -- optional
    -- action_names = { BTN1 = "Jump", BTN2 = "Dash" },          -- optional
    -- touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 }, -- optional
    -- touch_stick = "left",           -- optional; default false
    -- android_version_code = 2,       -- optional; default 1
    -- android_version_name = "1.1",   -- optional; default "1.0"
    -- orientation = "portrait",       -- optional; default "landscape"
    -- lua_vm = "luajit",              -- optional; default "lua55"
    -- export_exclude = { "tests" },   -- optional; default none
  }
end
```

`_config()` runs before the runtime is fully alive (the window doesn't exist
yet), so its return value is **read once at startup and cached**. Editing
`_config()` while the game is running changes no setting, on save or on
[Reset](live-reload.md#reset): restart the session to pick up changes. A reset that finds a
changed field says so in the console, naming it.

## Writing a `luajit` game

A `luajit` game runs on LuaJIT where the platform has it and on Lua 5.5
everywhere else, so it gets one standard library that's the same on both. Code
that works on your desktop then also works on every platform except Linux x64
and Windows x64:

- `bit` is LuaJIT's [BitOp](https://bitop.luajit.org/api.html) library on both
  VMs. Every operation works on 32-bit integers and returns a signed 32-bit result, so
  `bit.lshift(1, 31) == -2147483648` on both. `require("bit")` returns it too.
  - `bit.band(x, ...)`, `bit.bor(x, ...)`, `bit.bxor(x, ...)`: and, or, and exclusive or
    of all arguments. `bit.bnot(x)`: not.
  - `bit.lshift(x, n)`, `bit.rshift(x, n)`: shift by `n` bits. `bit.arshift(x, n)`: shift
    right and keep the sign.
  - `bit.rol(x, n)`, `bit.ror(x, n)`: rotate left or right by `n` bits.
  - `bit.tobit(x)`: `x` as a signed 32-bit integer. `bit.bswap(x)`: `x` with its bytes in
    the opposite order. `bit.tohex(x, n?)`: `x` as text in base 16, with `n` digits
    (default 8).
- `table.unpack` is available. Use it instead of `unpack`.
- `unpack`, `setfenv`, `jit` and `ffi` are gone, and `require("ffi")` fails.
  They exist on only one of the two VMs. There's no FFI. LuaJIT's extension
  modules `table.new`, `table.clear` and `string.buffer` can't be required
  either.

Stick to the language both VMs share: Lua 5.1 syntax plus `goto`. Lua 5.5 has
integer division (`//`), the bitwise operators (`&`, `|`, `~`, `<<`, `>>`) and
`<const>`, and LuaJIT has number suffixes (`LL`, `ULL`, `i`), `0b` literals and
non-ASCII names. Each of those works on only one VM. Use `bit.*` for bitwise
maths and `math.floor(a / b)` for integer division. In a `luajit` game,
`nekomata dev` reports any of them outside strings and comments as an error
naming the file and line, on every platform, and `nekomata export` refuses the
game until it's fixed.

Two differences `nekomata dev` can't see. LuaJIT lets you assign to a `for`
loop variable (`for i = 1, n do i = i + 1 end`), which Lua 5.5 rejects at load
time (`attempt to assign to const variable 'i'`): copy the value into a local
instead, `local j = i`. LuaJIT also allows a label repeated in a nested block
(`::skip::` inside a block that already sees a `::skip::`), which 5.5 rejects.
Either would run on your machine and fail on web, so `nekomata export` compiles
every `.lua` file a `luajit` game ships on Lua 5.5 first and refuses to export
if one fails, naming the file and line. Export with `nekomata`, not
`nekomata-jit`, which can't run that check. For each target where the game runs
on Lua 5.5 (web, macOS, Linux ARM64, Android), export prints a one-line note
saying so.

A `lua55` game (the default) sees plain Lua 5.5 and has no `bit`.

## Window sizing and scaling

You don't have to think about window size. The game is scaled to the window.
Games launch windowed at about two-thirds of the display, at the largest integer
scale that fits (so a 320x180 game opens at 4x, 1280x720, on a 1080p display).
A game larger than the display opens maximized. Players can resize the window
and toggle fullscreen with Alt+Enter or the pause menu; fullscreen is saved for
the next launch.

With [`pixel_perfect`](#_config) on, the game keeps an integer scale at every
window size. On Windows and Linux Nekomata turns off the OS high-DPI mode and scales in
real pixels, so integer scales land on whole pixels at fractional display
scaling (125%, 150%) too.

Set `initial_fullscreen = true` to launch fullscreen by default. Fullscreen at
launch follows, in order: the `--fullscreen` flag, the player's saved setting,
then `initial_fullscreen`.

## Lua API

**Philosophy:** keep it simple, name things clearly, and prefer fixed function
signatures.

**Style**: for Lua, 2 spaces indent with `snake_case` for locals, function
names, and table fields. `SCREAMING_SNAKE_CASE` for file-scope constants
(`local TICK = 0.12`, `gfx.COLOR_*`). Cross-frame globals are **`Capitalized`**.
The canonical game-state container is `State`, set inside `_init`. Module
imports kept as globals are `Player = require("player")`. Engine API (`gfx`,
`input`, `music`, `synth`, `song`, `effect`, `net`, `neko`, `util`, `anim`) stays
lowercase. A lint flags lowercase globals as a missing `local`: see
[Catching stray globals](live-reload.md#catching-stray-globals).

[View the Lua 5.5 docs for full language reference.](https://www.lua.org/manual/5.5/)

## Compound assignment operators

Nekomata runs each `.lua` source through a tiny preprocessor before handing it to
the Lua VM, adding compound assignment sugar:

| operator | rewrite     |
| -------- | ----------- |
| `+=`     | `x = x + y` |
| `-=`     | `x = x - y` |
| `*=`     | `x = x * y` |
| `/=`     | `x = x / y` |
| `%=`     | `x = x % y` |

```lua
State.score += 1
State.timer += dt
```

Limitations: the rewrite is line-anchored, so `if cond then x += 1 end` is left
as-is (use longhand). The LHS is duplicated verbatim, so `t[f()] += 1` calls
`f()` twice.

The included `.luarc.json` from `nekomata init` declares these as nonstandard
symbols so the lua-language-server does not underline them as syntax errors.

## Indexing

Sequence-style APIs (`gfx.spr`) are _1-based_ to match Lua conventions
(`ipairs`, `t[1]`, `string.sub`). `gfx.spr(1, ...)` draws the top-left sprite.

Palette constants are 1-based too: `gfx.COLOR_BLACK` is `1`, `gfx.COLOR_RED` is
`9`. Pico-8's familiar `0..15` numbering is shifted up by one across the board
so slot indices double as Lua array indices. Slot `0` is
`gfx.COLOR_TRUE_WHITE`; an index below `0` or above the active palette's length
renders as a magenta sentinel.

## Randomness

Lua's `math.random` is available as-is. Lua auto-seeds its PRNG at startup, so
each run of `nekomata dev` / `nekomata run` (and each launch of an exported binary)
produces a fresh sequence. No engine call is needed before calling
`math.random()`.

```lua
local n = math.random(1, 100)   -- integer in [1, 100]
local f = math.random()         -- float in [0, 1)
```

If you want a deterministic sequence (replays, tests, repeatable level
generation) call stock Lua's `math.randomseed(n)` from `_init`. See
[`examples/rng.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/rng.lua)
for a small demo.

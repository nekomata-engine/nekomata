# Debugging and shortcuts

With live reload, the quickest way to look inside a running game is `print`. Put one in
`_update` or `_draw`, save, and read the value in the terminal while the game goes on:

```lua
function _init()
  State = { player = { x = 10, y = 20 }, coins = { 3, 5 } }
end

function _update(dt)
  if input.pressed(input.BTN1) then
    print(neko.dump(State)) -- J, or a gamepad's south button
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  neko.debug.set("x", State.player.x) -- press ~ to see it
end
```

- `neko.dump(v)` turns any value into readable text, for `print` or for `gfx.text`.
  Lua's own `print(my_table)` only shows something like `table: 0x55a...`. Tables are
  written with everything inside them and their keys sorted, and lists in order. A
  table that contains itself shows as `<cycle>`, and functions, userdata and threads as
  placeholders.
- `neko.debug.set(key, value)` shows a value on the debug overlay, which **~** opens.
  This suits values that change each frame. See [Saves and menu](saves-and-menu.md).

To find script errors without playing, run
[`nekomata check`](project-layout.md#checking-for-script-errors). Your
[code editor](code-editors.md) can mark them in the code.

## Finding mistakes early

A wrong name in Lua gives `nil` and no error. The error comes later, somewhere else,
when something uses that `nil`. So check what you count on, above all in `_init` and at
the start of functions. The game then stops at the real mistake.

- `assert(cond, msg)` raises an error when `cond` is false or `nil`:
  `assert(player, "player is nil in _update")`.
- `error(msg)` raises an error. `nekomata dev` shows it on the game's screen, in red,
  with the calls that led to it.
- `print(debug.traceback())` prints the calls that led to this line.
- `pcall(fn, ...)` calls `fn`, and returns `false, msg` instead of stopping when it
  raises an error. Use it around code that may fail while the rest of the game should
  go on, such as reading optional data.

## Shortcuts

These keys work in every game, unless the table says otherwise:

| Key | What it does |
| --- | --- |
| **Esc**, **P**, **Enter**, gamepad **Start** | Opens the [pause menu](#the-pause-menu), unless [`_config`](game-loop.md#_config) turns it off. |
| **Alt+Enter** | Switches fullscreen on or off. |
| **Shift+M** | Mutes all sound, or turns it back on. |
| **~** | Shows the debug overlay: the frame rate and, in dev mode, the rows of `neko.debug.set`. |
| **F5**, **Ctrl+R**, **Cmd+R** | [Resets](live-reload.md#reset) the game. |
| **F8**, **Ctrl+F**, **Cmd+F** | Saves a [screenshot](#screenshots-and-gifs). On desktop only. |
| **F9**, **Ctrl+G**, **Cmd+G** | Saves the last 5 seconds as a [GIF](#screenshots-and-gifs). In `nekomata dev` only. |
| **Shift+Esc** | Quits the game. In `nekomata dev` only. |

Fullscreen is borderless. The choice is saved, and applies before the first frame the
next time. What else decides about fullscreen at the start is in
[Window sizing and scaling](game-loop.md#window-sizing-and-scaling).

Turning the sound back on with **Shift+M** sets the music and the sfx volume to 100%,
whatever they were before. Both are 100% until the player changes them in the pause
menu.

The volumes and the fullscreen choice are saved in `settings.json`, in the game's own
data folder, next to `save.json`. On the web they are in `localStorage`, under
`neko.settings.<game_id>`.

### The pause menu

**Esc**, **P**, **Start** and **BTN2** close the menu again. **Enter** picks the
selected row.

While the game is paused, `_update` doesn't run. `_draw` still runs each frame, with
the menu on top. Music pauses too, and goes on when the menu closes.

On a touch screen, tap a row to choose it. A tap on a volume makes it one step louder,
and silence comes after 100%.

On Android, the system's **Back** button or gesture opens the menu, goes back one page,
and closes it. The system bars are hidden, so with gestures the first swipe shows them
and the second one is Back.

### Screenshots and GIFs

Both go to your Downloads folder, at twice the game's size (640x360 for a 320x180
game). They are named after the game and the time, such as
`snake-20260101-120000.gif` for the `game_id` `com.example.snake`.

- A screenshot is a PNG with the exact colors of the game.
- `nekomata dev` always keeps the last 5 seconds or so of the game in memory. So save
  the GIF after the good moment, not before it. It has about 30 frames per second at
  most, and plays at the speed the game ran, also where the game stuttered.
- A game larger than 1280x720 isn't recorded. Screenshots work at every resolution.
- `nekomata run` and exported games don't record, because recording costs time in each
  frame.

## Verbose mode (`NEKOMATA_VERBOSE=1`)

Set `NEKOMATA_VERBOSE=1` in your shell to make Nekomata print more:

- **At the start**, right after `_init`: whether it is a debug or a release build, the
  platform, the settings of Lua's garbage collector, the resolution, the sprite size,
  whether the game has the pause menu, a palette of its own and a font of its own, the
  script's path, and how much memory Lua uses. This is useful in a bug report.
- **Every second**: the time of a frame in milliseconds (`avg`, `p50`, `p99` and
  `max`), how many frames took longer than 16.7 ms, and how much memory Lua uses, in KB.
  This shows a game that still runs, but slower.

Set `NEKOMATA_RAYLIB_VERBOSE=1` for the messages of raylib, the library under
Nekomata: graphics, audio device, gamepads, and textures in every frame. They are apart
because there are so many. For everything, set both:

```
NEKOMATA_VERBOSE=1 NEKOMATA_RAYLIB_VERBOSE=1 nekomata dev path/to/game
```

A game that runs well at 60 frames per second prints this:

```
[nekomata] -- startup snapshot --
[nekomata] build release on linux
[nekomata] gc inc pause=250 stepmul=200 stepsize=11200
[nekomata] resolution 320x180 pixel-perfect=off sprite-size=16
[nekomata] pause-menu=on palette=pico-8 font=bundled
[nekomata] script=examples/hello_nekomata.lua lua-heap-after-init=80 KB
[nekomata] -- end startup snapshot --
[nekomata] frame avg 16.67ms (p50 16.67 / p99 16.67 / max 16.67); over-budget 0/61; lua heap 164 KB
```

One that got slower prints this:

```
[nekomata] frame avg 43.21ms (p50 43.00 / p99 48.10 / max 51.20); over-budget 61/61; lua heap 12 KB
```

`avg` is two to three times as high, and every frame is over the limit. The `lua heap`
near zero says why: the garbage collector runs all the time, so nothing stays in memory
for longer than a frame.

In a web export, add `?verbose` to the page's address, as in
`http://localhost:3535/?verbose`, and read the browser's console.

Without the variable, this costs nothing.

### Colors in the terminal

Nekomata colors its own messages. It doesn't when its output goes to a file or another
program. To turn the colors off elsewhere, such as in a log viewer that doesn't show
them, set `NO_COLOR` to any value, as [no-color.org](https://no-color.org) describes:

- Linux, macOS: `NO_COLOR=1`
- PowerShell, for this session: `$env:NO_COLOR = "1"`. For all of them:
  `[Environment]::SetEnvironmentVariable("NO_COLOR", "1", "User")`
- cmd: `set NO_COLOR=1`

## How much fits in a frame

About this much fits in a frame at 60 frames per second, when a game does
nothing else:

| In one frame | Galaxy S23 | Laptop, in Chrome | Laptop, Linux build | Laptop, `luajit` |
| --- | ---: | ---: | ---: | ---: |
| Sprites of 16x16, one `gfx.spr` each | 49,000 | 56,000 | 71,000 | 58,000 |
| Shapes of 16x16, such as `gfx.rect_fill` | 11,000 | 22,000 | 28,000 | 35,000 |
| Labels of 16 characters that change | 2,900 | 4,200 | 4,500 | 4,700 |
| Points, each moved by 20 additions and multiplications and a square root | 140,000 | 160,000 | 210,000 | 2,200,000 |
| New tables with a string and a small table in them, soon thrown away | 31,000 | 45,000 | 51,000 | 9,300 |
| Triangles moved in Lua, drawn by one [`gfx.tri_batch`](3d.md) | 14,000 | 23,000 | 27,000 | 56,000 |
| **Everything at once: enemies** | **4,500** | **7,100** | **8,600** | **11,000** |

**The last row matters most**, because a real game does everything at once. Each of
its enemies moves, keeps away from its neighbours, and is drawn with a health bar.
Some have a label or make a table, and a song and a shader run all the time.

LuaJIT is about ten times as fast at arithmetic, but slower at making tables. A
[`luajit` game](game-loop.md#writing-a-luajit-game) gains most when it reuses its
tables.

The numbers are a guide, not a promise. They are rounded down, and come from a
Samsung Galaxy S23 and a laptop with an AMD Ryzen AI 9 HX 370 and its built-in
graphics at 1920x1080, in December 2026. Your players may have slower machines, so
leave room.

To measure your own machine, see
[docs/stress-test.md](https://github.com/nekomata-engine/nekomata/blob/main/docs/stress-test.md).
It says how to run the test on a computer, in a browser and on a phone, for which you
need the engine's source. It also says what each number counts, and has the full
results.

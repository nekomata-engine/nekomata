# Debugging and shortcuts

With live reload, the fastest debugging loop is usually `print`. Drop a `print`
into `_update` or `_draw` with the value you care about, save, and watch it tick
in the terminal while the game keeps running.

For tables, stock `print(my_table)` shows something like `table: 0x55a...` which
isn't useful. Use `neko.dump(t)` to get a recursive pretty-print of any value:

```lua
print(neko.dump(state))
```

Tables are recursed with sorted keys; arrays render in order; cycles show as
`<cycle>`; functions / userdata / threads show as placeholders. The result is a
string, so you can also draw it on screen during dev with `gfx.text`.

Other Lua tools worth knowing:

- `print(debug.traceback())` writes the current call stack to stdout. Useful for
  "how did we get here?" questions.
- `assert(cond, msg)` raises an error when `cond` is falsy. A cheap way to guard
  invariants: `assert(player, "player is nil in _update")`.
- `error(msg)` raises an error directly. In `nekomata dev` it propagates to the
  in-game error overlay (the red screen with the traceback), so you can stop the
  world when state is clearly wrong rather than chase a quiet corruption several
  frames later.
- `pcall(fn, ...)` calls `fn` and returns `false, msg` instead of unwinding when
  it errors. Use it around code that might fail (parsing optional data, loading
  from a fragile source) when the rest of the game should keep running.

A small amount of defensive programming pays off well in Lua. The language is
dynamic and silent: a typo turns a real value into `nil`, and you find out
several frames downstream when something unrelated tries to index that nil.
Asserting your assumptions, especially in `_init` and at function boundaries,
collapses that distance: the failure points at the real bug instead of at the
chain reaction it caused.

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

LuaJIT is about ten times as fast at arithmetic, but slower at making tables: a
`luajit` game gains most when it reuses its tables.

The numbers are a guide, not a promise. They are rounded down, and come from a
Samsung Galaxy S23 and a laptop with an AMD Ryzen AI 9 HX 370 and its built-in
graphics at 1920x1080, in December 2026. Your players may have slower machines, so
leave room.

To measure your own machine, get the engine's source and run `just stress-test`, or
`just stress-test luajit`.
[docs/stress-test.md](https://github.com/nekomata-engine/nekomata/blob/main/docs/stress-test.md)
says how to run it in a browser and on a phone, what each number counts, and has the
full results.

## Verbose mode (`NEKOMATA_VERBOSE=1`)

Set `NEKOMATA_VERBOSE=1` in your shell to turn on two extra streams:

- **Startup snapshot.** A one-shot summary printed right after `_init`: build
  profile (debug / release), platform, Lua GC params, resolution, sprite size,
  whether the pause menu / a custom palette / a custom font are in use, the
  script path, and Lua heap size after `_init`. Useful to paste into bug
  reports.
- **Per-second frame summary.** A rolling line emitted once per second with
  frame time stats (`avg / p50 / p99 / max` ms), the count of frames over the
  16.7 ms budget, and the current Lua heap in KB. Designed to catch the class of
  regression where everything still _runs_ but slower (e.g. a GC tuning slip-up
  that turned 16 ms frames into 43 ms frames silently).

Raylib's own boot chatter (GL info, audio device, gamepad detection) and its
per-frame TEXTURE log are gated separately on `NEKOMATA_RAYLIB_VERBOSE=1`. Kept
distinct so the diagnostics stream doesn't get buried under raylib's per-frame
output. Set both when you need everything:

```
NEKOMATA_VERBOSE=1 NEKOMATA_RAYLIB_VERBOSE=1 nekomata dev path/to/game
```

Example output for a healthy 60 FPS game:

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

A regression of the "still runs but slower" shape would show:

```
[nekomata] frame avg 43.21ms (p50 43.00 / p99 48.10 / max 51.20); over-budget 61/61; lua heap 12 KB
```

`avg` jumped 2-3×, `over-budget` is at the cap, and `lua heap` is pinned near
zero (the GC is sweeping every allocation, so nothing survives the frame).

On web exports, add `?verbose` to the page URL (e.g.
`http://localhost:3535/?verbose`) to get the same streams in the browser
console.

Output is zero overhead when the env var is not set: the formatting macros
short-circuit before touching the format args.

Set `NO_COLOR=1` (any value, presence is what's checked) to suppress the ANSI
color escapes on `nekomata`'s own log lines. Useful when piping output to a file or
a CI log viewer that doesn't render ANSI cleanly. Nekomata follows the
[no-color.org](https://no-color.org) convention and also auto-disables color
when stdout/stderr isn't a terminal, so most pipe / redirect cases are already
covered without setting anything. PowerShell honors the same env var; set it for
the current session with `$env:NO_COLOR = "1"`, or persistently via
`[Environment]::SetEnvironmentVariable("NO_COLOR", "1",
"User")`. cmd uses
`set NO_COLOR=1`.

## Shortcuts

- Press **~** (grave/tilde) to toggle the debug overlay: the frame rate plus,
  in dev mode, the rows set with `neko.debug.set`. Hidden by default in `dev`.
- Press **Alt+Enter** to toggle borderless fullscreen. Persists in
  `settings.json` and applies before the first frame on the next launch. How
  that saved choice ranks against `--fullscreen` and `initial_fullscreen` is in
  [Window sizing and scaling](game-loop.md#window-sizing-and-scaling).
- Press **Esc**, **P**, **Enter**, or gamepad **Start** to pause. **Esc**, **P**,
  **Start** and **BTN2** close the menu; inside it, **Enter** picks the
  selected item. On Android, the system's **Back** button or gesture opens the
  menu, goes back one page and closes it. The system bars are hidden, so with
  gestures the first swipe shows them and the second one is Back. On a touch
  screen, tap a row to choose
  it: a tap on a volume makes it one step louder, and silent comes after 100%.
  While paused, `_update` is skipped but `_draw` still
  runs each frame, with the pause overlay rendered on top. Music pauses on menu
  open and resumes on close.
- Press **Shift+Esc** in dev mode to quit the game.
- In dev mode (`nekomata dev`), the engine keeps the last ~5 seconds of gameplay
  in memory at all times. Press
  **F9** or **Cmd/Ctrl + G** to write that buffer out as a GIF in your user
  Downloads dir, named `<game>-YYYYMMDD-HHMMSS.gif` (where `<game>` is the short
  form of your `_config().game_id`, e.g.
  `~/Downloads/snake-20260101-120000.gif`). Upscaled 2x (640×360) so they read
  well when embedded online. Rolling buffer: trigger the save after the cool
  moment, not before. Per-frame timing reflects real frame dt clamped to a 30fps
  floor, so a game that stutters produces a GIF that plays at the same pace as
  the game ran.
  `nekomata run` and exported games don't run the recorder, so players never
  pay its per-frame cost; there F9 / Cmd+G do nothing.
- Press **F8** or **Cmd/Ctrl + F** to save a PNG screenshot to the same
  Downloads bucket. Same 2x upscale as the gif recorder, lossless,
  palette-exact.
- Press **Shift+M** to toggle audio mute. Volumes flip between `0.0` and the
  values stored in `settings.json` (both music and sfx default to `1.0` on first
  boot, then track whatever the player set via the pause menu). Settings live in
  the same per-game OS data dir as `save.json`; on web they're routed through
  `localStorage` under `neko.settings.<game_id>`.

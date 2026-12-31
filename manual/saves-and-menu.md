# Saves and menu

The `neko` table is for what surrounds the game: save data, rows of your own in the pause
menu, fullscreen, quitting, and which platform the game runs on.

This game keeps its best score, and has a row in the pause menu to clear it:

```lua
function _config()
  return { name = "My Game", game_id = "com.you.mygame" }
end

function _init()
  State = { score = 0, saved = neko.load() or { best = 0 } }
  neko.menu_item("Clear best score", function()
    State.saved.best = 0
    neko.save(State.saved)
  end)
end

function _update()
  if input.pressed(input.BTN1) then State.score = State.score + 1 end
  if State.score > State.saved.best then
    State.saved.best = State.score
    neko.save(State.saved)
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Score: " .. State.score .. "  Best: " .. State.saved.best, 8, 8, gfx.COLOR_WHITE)
end
```

Other functions of `neko` have chapters of their own: `neko.read_json`, `neko.read_text`
and `neko.to_json` are in [Game data](game-data.md), and `neko.dump` is in
[Debugging and shortcuts](debugging.md).

## Game and platform

- `neko.GAME_W`, `neko.GAME_H`: the size of the game's picture in pixels, 320 and 180
  unless [`_config`](game-loop.md#_config) sets another.
- `neko.SPRITE_SIZE`: the side of one cell in `sprites.png`, in pixels. It is 16 unless
  `_config().sprite_size` sets another. Use it to place tiles on a grid:
  `gfx.spr(idx, col * neko.SPRITE_SIZE, row * neko.SPRITE_SIZE)`.
- `neko.PLATFORM`: what the game was built for: `"web"`, `"android"`, `"macos"`,
  `"linux"`, `"windows"` or `"unknown"`.
- `neko.IS_DEV`: true under `nekomata dev`, false under `nekomata run` and in exported
  games. Use it for debug views and developer menus:

  ```lua
  if neko.IS_DEV then
    gfx.text("debug", 0, 0, gfx.COLOR_GREEN)
  end
  ```

- `neko.IS_RELEASE`: the opposite of `neko.IS_DEV`.
- `neko.VERSION`: the version of the engine that runs the game, as text: `"4.4.0"`, or
  `"4.4.0-dev"` for a build between releases. Show it in credits or a bug report.
- `neko.elapsed`: the seconds since the game was started, in real time. It changes once
  per frame, before `_update`, so every read in one frame gives the same value. A
  [reset](live-reload.md#reset) doesn't set it back.

## Text size

`neko.measure_text(text, scale?, spacing?)` returns the `width, height` of a text in
pixels, in the game's font, as `gfx.text_ex` draws it at that `scale` (default `1`) and
`spacing` (default `0`). It draws nothing, so you can call it anywhere, `_init` included.

```lua
local w, h = neko.measure_text("Game Over")
gfx.text("Game Over", (neko.GAME_W - w) / 2, (neko.GAME_H - h) / 2, gfx.COLOR_WHITE)
```

## Saves

- `neko.save(t)`: saves a table. It replaces what was saved before.
- `neko.load()`: the saved table, or `nil` when there is none, as on the first run.

Both need a [`game_id`](game-loop.md#_config) in `_config()`, which keeps the saves of
different games apart. There is one save for each game, with no slots: put your own
structure inside it, such as settings, unlocks and the current run.

When the player picks **Clear Save Data** in the pause menu, the save is deleted and the
game [resets](live-reload.md#reset): `_init` runs again, and `neko.load()` returns `nil`.

For achievements, copy the
[achievements library](https://nekomata-engine.github.io/community/libraries/achievements.html)
into your game: one Lua file that unlocks each one once, counts towards goals
and gives you a table to save.

**What a table can hold.** The save is a JSON file, so tables, strings, numbers, booleans
and `nil` work, and functions and userdata raise an error. Keep these out yourself: NaN and
infinite numbers don't come back as numbers, and a table that contains itself, directly
or further down, crashes the game. The keys of a table must be either all strings, or the whole numbers from 1 to `n`
without gaps. `{ [6] = 1, [7] = 2 }` and `{ [1] = "x", [3] = "z" }` raise an error. For
numbers with gaps, turn the keys into text: `{ [tostring(level)] = time }`.

**Where saves are:**

- Linux: `~/.local/share/<game_id>/save.json`
- macOS: `~/Library/Application Support/<game_id>/save.json`
- Windows: `%APPDATA%\<game_id>\save.json`
- Android: `<game_id>/save.json` in the app's private data folder
- Web: the browser's `localStorage`, under the key `neko.save.<game_id>`

Except on the web, a save is written to `save.json.tmp` first and then renamed. So a crash
while saving leaves the previous save as it was.

## Pause menu rows

- `neko.menu_item(label, callback)`: adds a row to the first page of the pause menu,
  between Continue and Settings. The menu closes after `callback` runs. Return `true`
  from it to keep the menu open, for a row the player may want to pick again.
- `neko.clear_menu_items()`: removes every row you added. Use it to change the rows
  during the game, for example between the title screen and a level.

```lua
neko.menu_item("Skip level", function() State.level = (State.level or 1) + 1 end)
neko.menu_item("Add 10 coins", function()
  State.coins = (State.coins or 0) + 10
  return true -- keep the menu open
end)
```

There can be up to 3 rows, and one more raises an error. A label that is there already
keeps its place and gets the new callback, so adding the same row again makes no second
one. A [reset](live-reload.md#reset) removes the rows before `_init` runs, so add them
in `_init`.

The rows don't show in a game that turns off the built-in menu with `pause_menu = false` in
[`_config`](game-loop.md#_config).
[`examples/menu_item.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/menu_item.lua)
has different rows for each scene.

## Fullscreen and quitting

The pause menu has these already. The functions are for a menu of your own:

- `neko.toggle_fullscreen()`: switches fullscreen on or off, and returns the new state. The
  window changes at the start of the next frame. The choice is saved, as when the player
  uses the pause menu or Alt+Enter.
- `neko.is_fullscreen()`: true when the game is fullscreen.
- `neko.quit()`: ends the game. On the web, the page stays open and the picture stops on the
  last frame, so leave the choice out there:

```lua
local choices = { "Resume", neko.is_fullscreen() and "Window" or "Fullscreen" }
if neko.PLATFORM ~= "web" then choices[#choices + 1] = "Quit" end
```

[`examples/custom_menu.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/custom_menu.lua)
is a pause menu made this way.

## Values on the debug overlay

- `neko.debug.set(key, value)`: shows `key: value` as a row on the **debug overlay**, under
  the frame rate. Press **~** to see it. Any value works, `nil` included, without
  `tostring`. Setting a key again changes its row, and rows stay in the order each key was
  first set.
- `neko.debug.get(key)`: the text last set for `key`, or `nil`.

```lua
function _init()
  State = { x = 160, is_on_ground = true }
end

function _update()
  neko.debug.set("x", math.floor(State.x))
  neko.debug.set("on ground", State.is_on_ground)
end
```

Rows show only under `nekomata dev`, so players never see them, but both functions work in
every build. A [reset](live-reload.md#reset) clears the rows, and live reload keeps them.
See [`examples/debug.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/debug.lua).

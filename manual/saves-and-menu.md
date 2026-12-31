# Saves and menu

Engine-level info.

- `neko.GAME_W`, `neko.GAME_H` — game render dimensions (320, 180).
- `neko.SPRITE_SIZE` — side length, in pixels, of one cell in `sprites.png`
  (default 16, set via `_config().sprite_size`). Use it for tile-grid math
  instead of hardcoding 16:
  `gfx.spr(idx, col * neko.SPRITE_SIZE, row * neko.SPRITE_SIZE)`.
- `neko.IS_DEV` — `true` when running under `nekomata dev`; `false` under
  `nekomata run` and inside exported binaries. Useful for gating debug overlays,
  dev menus, verbose logging:

  ```lua
  if neko.IS_DEV then
    gfx.text("debug", 0, 0, gfx.COLOR_GREEN)
  end
  ```

- `neko.IS_RELEASE` — the inverse of `neko.IS_DEV`. Reads nicer than
  `not neko.IS_DEV` when gating release-only code.
- `neko.VERSION` — the version of the engine that runs the game, as text:
  `"4.4.0"`, or `"4.4.0-dev"` for a build between releases. Show it in credits
  or a bug report:

  ```lua
  gfx.text("nekomata " .. neko.VERSION, 4, 4, gfx.COLOR_WHITE)
  ```

- `neko.elapsed` — wall-clock seconds since the session started, updated once
  per frame before `_update`. Frame-stable (every read in one frame returns the
  same value). Survives [Reset](live-reload.md#reset).
- `neko.measure_text(text, scale?, spacing?)` — returns two values,
  `width, height` in pixels, for `text` rendered in the game's font, exactly as
  `gfx.text_ex` draws it at `scale` (default `1`) and `spacing` (default `0`).
  It lives on `neko` rather than `gfx` because it draws nothing: call it from
  `_init` to pre-compute layouts, or from `_update` / `_draw` for dynamic
  strings.

  ```lua
  local w, h = neko.measure_text("Game Over")
  gfx.text("Game Over", (neko.GAME_W - w) / 2, (neko.GAME_H - h) / 2,
           gfx.COLOR_WHITE)
  ```

- `neko.debug.set(key, value)` — show `key: value` as a row on the **debug
  overlay** (press **~**), under the frame rate. `value` is turned into text the
  way `gfx.text` does, so numbers, booleans and `nil` need no `tostring`. Rows
  keep the order each key was first set; setting a key again updates its row in
  place. Rows draw only in dev mode, so a shipped game never shows them, but
  `set` and `get` work in every build. [Reset](live-reload.md#reset) clears them; live reload
  keeps them.
- `neko.debug.get(key)` — the text last set for `key`, or `nil`.

  ```lua
  function _update(dt)
    neko.debug.set("x", math.floor(State.x))
    neko.debug.set("on ground", State.on_ground)
  end
  ```

  See
  [`examples/debug.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/debug.lua).
- `neko.save(t)` — serialize a Lua table as JSON and persist it. Saves are
  per-game (namespaced by `game_id` in `_config()`) so games made with nekomata
  don't clobber each other.
- `neko.load()` — return the previously saved table, or `nil` on first run.

  ```lua
  function _config()
    return { name = "My Game", game_id = "com.you.mygame" }
  end

  function _init()
    State = neko.load() or { score = 0, best = 0 }
  end

  function _update(dt)
    -- ... gameplay updates State.score, State.best ...
    neko.save(State)  -- call whenever you want to persist
  end
  ```

  Save data is one JSON file. Nest your own structure inside it (settings,
  unlocks, run state). There are no slots at the engine level.

  When the player picks **Clear Save Data** in the pause menu, the save is
  deleted and the game [resets](live-reload.md#reset): `_init` runs again and `neko.load()`
  returns `nil`, as on the first run.

  For achievements, copy the
  [achievements library](https://nekomata-engine.github.io/community/libraries/achievements.html)
  into your game: one Lua file that unlocks each one once, counts towards goals
  and gives you a table to save.

  Where saves live:
  - Linux: `~/.local/share/<game_id>/save.json`
  - macOS: `~/Library/Application Support/<game_id>/save.json`
  - Windows: `%APPDATA%\<game_id>\save.json`
  - Web: `localStorage`, key `neko.save.<game_id>`

  `neko.save` and `neko.load` need a [`game_id`](game-loop.md#_config).

  Native writes are atomic (`save.json.tmp` + rename), so a crash mid-write
  leaves the previous save intact. JSON values must be representable: tables,
  strings, numbers, booleans, nil. Functions, userdata, NaN, and circular tables
  raise an error.

  **Table keys must be either all strings (a map) or a dense `1..n` integer
  array.** JSON has no integer-keyed map type, so sparse integer keys like
  `{[6]=1, [7]=2}` and gaps like `{[1]="x", [3]="z"}` raise a clear error
  instead of silently truncating. If you want a map indexed by integers,
  stringify the keys (`{[tostring(level)] = time}`); if you want a list, fill
  `1..n`.

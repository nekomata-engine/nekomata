# Game data

## Loading game data: JSON and text

Drop arbitrary game data (levels, dialog, tunable configs) under a `data/`
directory at your project root. `nekomata export` bundles the whole tree, so the
same paths resolve identically in dev and in exported builds.

- `neko.read_json(path)` — reads `data/<path>` as JSON and returns a Lua table.
  JSON arrays come back as 1-indexed Lua arrays; JSON objects come back as
  tables with string keys. Errors loudly on malformed JSON, missing file, or
  non-UTF-8 bytes.
- `neko.read_text(path)` — reads `data/<path>` as a UTF-8 string. Use for
  hand-rolled formats: CSV grids, dialog scripts, anything you want to parse
  yourself in Lua.

Paths are forward-slash relative to `data/`. Nested subdirs are fine
(`data/levels/01.json` → `neko.read_json("levels/01.json")`). Backslashes,
absolute paths, and `..` segments are rejected at the vfs boundary so a
malicious or buggy path can't escape `data/`.

```lua
function _config()
  return { name = "Tile Demo" }
end

-- Read at the top of the chunk so live reload picks up edits to the JSON
-- without needing F5.
local levels = neko.read_json("levels.json")
local intro  = neko.read_text("dialog/intro.txt")

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text(intro, 4, 4, gfx.COLOR_WHITE)
  -- ... iterate `levels` ...
end
```

A save to a file under `data/` triggers the same
[live reload](live-reload.md) a `.lua` save does. Exported
games have no live reload and read each file once from the bundle.

For CSV, use `read_text` + Lua splitting. A 3-line `string.gmatch` covers the
simple-grid case (see `examples/level_from_csv/`).

## Encoding a Lua table as JSON

`neko.to_json(t)` returns a pretty-printed JSON string for any Lua table. It
shares the validator with `neko.save`, so the same shape rules apply: keys are
all strings or a dense `1..n` integer array; functions, userdata, NaN, and
cycles raise an error with a clear message.

Useful when you want JSON without going through the save file: in-game devtools
overlays, structured stdout logs, ad-hoc state inspection, or feeding data into
another tool. Pair with `neko.read_json` if you ever want to round-trip; reach
for `neko.dump` instead when you want a Lua table you could `require` or
forgiving pretty-print that tolerates cycles and mixed-key tables.

```lua
local payload = { score = 200, run = { seed = 42, deaths = 1 } }
print(neko.to_json(payload))
-- {
--   "score": 200,
--   "run": { "seed": 42, "deaths": 1 }
-- }
```

See `examples/to_json.lua` for a runnable demo.

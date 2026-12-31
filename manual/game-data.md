# Game data

Levels, dialogs and settings can be files of their own, in place of Lua code. Put them in
a `data/` folder in your project, and read them as JSON or as text. `nekomata export` puts
the whole folder into the game, so the same paths work in exported games.

With these two files:

```json
{ "start": { "x": 40, "y": 90 }, "coins": [{ "x": 120, "y": 60 }, { "x": 200, "y": 90 }] }
```

```text
Collect all the coins!
```

saved as `data/levels/01.json` and `data/intro.txt`, this `main.lua` draws the level:

```lua
local LEVEL = neko.read_json("levels/01.json")
local INTRO = neko.read_text("intro.txt")

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text(INTRO, 4, 4, gfx.COLOR_WHITE)
  gfx.circ_fill(LEVEL.start.x, LEVEL.start.y, 4, gfx.COLOR_GREEN)
  for _, coin in ipairs(LEVEL.coins) do
    gfx.circ_fill(coin.x, coin.y, 3, gfx.COLOR_YELLOW)
  end
end
```

## Loading game data: JSON and text

- `neko.read_json(path)`: reads the JSON file `data/<path>` as a Lua table. A JSON array
  becomes a list that starts at 1, and a JSON object a table with text keys. A missing
  file, broken JSON or bytes that aren't UTF-8 raise an error. Leave a value out in place
  of writing `null`: `null` doesn't become `nil`, and counts as true in an `if`.
- `neko.read_text(path)`: reads the file `data/<path>` as a string, which has to be UTF-8.
  Use it for formats you split up in Lua, such as a grid in CSV or a dialog script.

**Paths** start inside `data/` and use forward slashes, also on Windows. Folders inside it
are fine. Backslashes, absolute paths and `..` raise an error, so a path can't leave
`data/`.

**Read files at the top level of a script**, as in the example. A save to a file in `data/`
starts a [live reload](live-reload.md), as saving a script does, and the new data is there
at once. Data that is read in `_init` needs a reset (F5). Exported games have no live
reload and read their own copy of each file.

**CSV** takes a few lines of Lua, with `neko.read_text` and `string.gmatch`:
[`examples/level_from_csv`](https://github.com/nekomata-engine/nekomata/tree/main/examples/level_from_csv)
loads a level from a grid.

## Encoding a Lua table as JSON

`neko.to_json(t)` turns a Lua table into JSON text, with line breaks and indents. Use it for
a log, a debug view, or data for another program.

```lua
local payload = { score = 200, run = { seed = 42, deaths = 1 } }
print(neko.to_json(payload))
-- {
--   "run": {
--     "deaths": 1,
--     "seed": 42
--   },
--   "score": 200
-- }
```

A table can hold the same as in a [save](saves-and-menu.md#saves). To look at a table that
JSON can't hold, use `neko.dump`, which takes [any value](debugging.md). `neko.read_json` reads such JSON back from a file.

[`examples/to_json.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/to_json.lua)
is a runnable demo.

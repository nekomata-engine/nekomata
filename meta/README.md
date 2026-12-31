# Nekomata Lua API Meta Stubs

`nekomata.lua` in this directory is a **type-declaration file** for
[lua-language-server][lls]. It describes every global, table, constant, and
callback that the Nekomata runtime exposes to game scripts so the LSP can give
editors completion, hover docs, and type-checking — **the file is never
executed**, the `---@meta` pragma at the top marks it as declarations-only.

The repo's `.luarc.json` points the LSP at this folder via `workspace.library`,
so any `.lua` file in the workspace gets the Nekomata API in scope automatically.

## When to edit this file

Any time you change the Lua-facing API (the bindings CLAUDE.md's `api.rs`
entry places), mirror the change here.
Common cases:

| Rust change                                        | Meta change                                        |
| -------------------------------------------------- | -------------------------------------------------- |
| New global table (e.g. `lua.globals().set("x",…)`) | Add a `---@class`, annotate, then declare `x = {}` |
| New field on an existing table                     | Add a `---@field name type  description` line      |
| New function on a table                            | Add doc block + `function tbl.name(args) end`      |
| Changed function signature                         | Update the `---@param` / `---@return` lines        |
| New constant                                       | Add as `---@field NAME type` on the owning class   |

Then run `just cheatsheet`, which puts the change in the manual's cheatsheet.

If you forget to update this file, everything still _runs_ — the LSP just warns
on the new symbol ("undefined global", "unknown field") or shows stale types on
hover.

## Order and groups

The file is in the order someone needs things while building a game: callbacks
and `_config`, `gfx`, `effect`, `anim`, `music`, `synth`, `song`, `input`,
`util`, `neko`, `net`, `bit`. Inside a table, functions are grouped by what they
act on, simple before variants (`gfx.rect` before `gfx.rect_ex`), everyday
before advanced.

Each group starts with its title, a line of its own:

```lua
-- ## Graphics: shapes

---Sets a single pixel.
```

- A line that starts with `-- ## ` is always a title, and the rest of the line
  is its text. The group goes on to the next title.
- Titles are written out in full (`Input: mouse`, not `Mouse`), and no two are
  the same.
- Keep the blank line on both sides. Without the one below, code editors show
  the title in the hover text of the next function. A test checks this.
- A class can be declared again in a later group to put some of its constants
  there, as `Nekomata.Input` is for the mouse buttons and the keys. The language
  server puts the fields together.

Put a new function in the group it belongs to, next to the ones it's used with.

## The cheatsheet

The manual's cheatsheet is made from `nekomata.lua`. After a change to it, run
`just cheatsheet` and commit both: `just ok` fails while they differ.

- A group's title is the cheatsheet's title.
- A function's note is the first sentence of its comment. Write that sentence to
  stand alone on one line: at most 100 characters, with what someone needs to
  use the function. Details go in the sentences after it. `just ok` reports a
  longer one, and a function without a comment.
- A field's note is the first sentence of its description.
- Fields and constants without a description of their own share a line. A comment
  above a constant is the note of the constants from there on.
- The fields of a table that a function takes come right after the function,
  each with the way to it: `opts.volume`, `data.rows[n].stop`. The way comes
  from the parameter's name.
- An object's methods and fields are named after its local: `Timer` is `timer`.

## EmmyLua cheatsheet

Only the annotations actually used in `nekomata.lua`. Full reference:
[LuaLS annotations docs][ann].

```lua
---@meta                       -- required; marks this as declarations-only

---@class Name                 -- declare a type (for tables/userdata)
---@field key type  description
---@field other type

---@param name type  description
---@return type  description
function tbl.fn(name) end      -- body is empty; only the signature matters
```

Types: `nil`, `boolean`, `number`, `integer`, `string`, `table`, `function`, a
class name (`Nekomata.Gfx`), or a union (`integer|string`). Lua 5.5 distinguishes
`integer` from `number` — use `integer` for constants and key codes, `number`
for coordinates/times.

## Example: adding a new gfx function

Say you add `gfx.circle(x, y, r, color)` among the drawing closures in
`src/session.rs`. The meta entry:

```lua
---Draws a filled circle centered at (x, y) with radius r.
---@param x     number
---@param y     number
---@param r     number
---@param color integer  a gfx.COLOR_* constant
function gfx.circle(x, y, r, color) end
```

Put it in the `-- ## Graphics: shapes` group of `nekomata.lua`.

[lls]: https://luals.github.io/
[ann]: https://luals.github.io/wiki/annotations/

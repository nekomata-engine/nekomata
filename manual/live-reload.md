# Live reload

In dev mode, saving a `.lua` file (or anything under `data/`) triggers a live
reload: the engine clears your modules, re-runs the main script and every
`require`, and swaps in the new `_update` and `_draw`. `State` is kept and
`_init` does not run again, so you can tweak code mid-play without losing your
progress. A save that doesn't compile is ignored until you fix it: the game
keeps running the previous code and the error shows on screen. Because every
file re-runs from the top on each save, a few rules decide whether an edit
lands cleanly.

## Mutable state goes in `State`

Everything that changes while the game runs lives in a single capitalized
global, conventionally `State`, assigned only inside `_init`. `_init` runs once
at startup and on [Reset](#reset), so the table outlives live reloads. A file's
`local` bindings are re-bound on every save, so a `local State` at the top of a
file would be replaced by a fresh table and wipe the running game.

That includes caches and counters inside **modules** (files you `require`). A
module holds no mutable state: keep its functions and constants there, and its
data in `State`.

```lua
-- enemy.lua
local Enemy = {}

-- Don't: `local next_id = 1` here resets to 1 on every save.
function Enemy.spawn(x, y)
  State.next_enemy_id = (State.next_enemy_id or 0) + 1
  return { id = State.next_enemy_id, x = x, y = y }
end

return Enemy
```

Constants stay as file-scope `local`s: re-binding to the same value each reload
is harmless, and tuning one shows up on the next save. Required modules can be a
file-scope `local Foo = require("foo")`, or a capitalized global
`Foo = require("foo")` if you want `Foo` reachable from every file.

## Classes live in their own module

When a module returns a table, a live reload keeps that same table and
updates it in place: edited fields are copied in, removed ones are cleared, and
its metatable is replaced. Objects already in `State` that were made with
`setmetatable(obj, Enemy)` call the edited methods on the next frame, including
objects spawned after an earlier reload.

```lua
-- enemy.lua
local Enemy = {}
Enemy.__index = Enemy

function Enemy.new(x, y)
  return setmetatable({ x = x, y = y }, Enemy)
end

function Enemy:update(dt)
  self.x = self.x - 20 * dt -- edit the speed, save: existing enemies follow
end

return Enemy
```

Only the table a module returns keeps its identity, and only its top-level
fields are merged: a nested table such as `Enemy.stats = { hp = 3 }` is
replaced. A class defined in the main script, or in a table the module doesn't
return, is a new table after each save, and objects already in `State` keep the
old methods until you [reset](#reset). So put each class in its own file and
`return` it.

## The top level of a file only declares things

The top level of a file is for locals, functions, `require`s and data reads
(`neko.read_json`, `neko.read_text`). Those are safe to repeat on every save.
Actions belong in `_init` or the callbacks: starting a sound or a song,
setting a shader, spawning things. At the top level they run again on each
save: a jingle plays again, or a second copy of a song starts under the first.

```lua
local LEVELS = neko.read_json("levels.json") -- a read: fine at the top
local START = require("instruments.start") -- a read too

-- Don't: `synth.sfx(START)` here would play on every save.

function _init()
  State = { level = 1 }
  synth.sfx(START) -- an action: runs once, and again on reset
  gfx.shader_set("crt")
end
```

## Adding a field to `State` mid-session

`_init` doesn't run on a live reload, so a field you add to it mid-session
doesn't exist yet in the running game. Initialise it where it's used instead:

```lua
function _update(dt)
  State.combo = State.combo or 0 -- new field: appears on the next save
  if input.pressed(input.BTN1) then
    State.combo = State.combo + 1
  end
end
```

There is no reload hook. Press F5 to [reset](#reset) when you'd rather start
over with the new `_init`.

## Closures stored in `State` go stale

A function stored in `State` is the version from before the save: live reload
replaces the code in your files, not the values in `State`. Store a key and look
the behaviour up by it each frame, so the lookup always finds the current code.
A [state machine](util.md) does this for you: the owner keeps its state's name,
and the machine looks the state up on every call. By hand, keep the current
scene's name in `State`, not the scene table:

```lua
local SCENES = {
  menu = require("scenes.menu"),
  gameplay = require("scenes.gameplay"),
}

function _init()
  State = { scene = "menu" } -- not `scene = SCENES.menu.update`
end

function _update(dt)
  SCENES[State.scene].update(dt)
end
```

## Catching stray globals

lua-language-server's `lowercase-global` lint catches the most common footgun:
forgetting `local` and accidentally creating a global named `score`, `timer`,
etc. It is on by default at Information severity, so the editor shows it as a
hint, and a command-line `lua-language-server --check` needs
`--checklevel=Information` to report it. Capitalize anything you actually mean
to make global; lowercase top-level assignments get flagged. The engine API
tables are lowercase but exempt, through the `meta/nekomata.lua` that
`nekomata init` writes.

See
[`examples/hello_nekomata.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/hello_nekomata.lua)
and
[`examples/input.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/input.lua)
for some examples.

## Reset

Press **F5** (or **Ctrl+R** / **Cmd+R**) to reset the game; the pause menu's
**Reset Game** item does the same, and **Clear Save Data** does it once the save
is deleted. Where a live reload keeps your game state, a
reset throws it all away without restarting the session: the engine builds a
fresh Lua state, runs your main script and its `require`s from scratch, calls
`_config`, and then calls `_init`.

What a reset clears:

- All Lua state: `State`, every other global, loaded modules and file-scope
  locals. Nothing from the previous run survives, including the tables
  [live reload keeps](#classes-live-in-their-own-module).
- `neko.menu_item` registrations. Registrations at the top level of a file or in
  `_init` run again and put them back.
- In-flight engine effects (`effect.flash`, `effect.screen_shake`,
  `effect.hitstop`, `effect.slow_mo`) and `neko.debug` rows.
- Playing songs and held synth voices.
- [Connections](connections.md), which all close.
- The pause menu, which closes so the fresh run isn't paused behind it.

What a reset leaves alone:

- `neko.elapsed` keeps counting from session start. Track your own counter in
  `State`, set in `_init`, for a per-run timer.
- Music and sound effects already playing. Stop them in `_init` if you want silence on
  reset.
- On-disk state: save data (unless **Clear Save Data** did the reset, which
  deletes it first), pause-menu volumes, the fullscreen setting, and
  keyboard / gamepad remaps.
- Loaded assets (`sprites.png`, images, samples, music).
- The window, and every other [`_config`](game-loop.md#_config) setting: changes apply on
  the next restart.

Use `neko.IS_DEV` in `_init` to set up `State` in the scene or situation you are
refining, so each reset drops you straight back into it.

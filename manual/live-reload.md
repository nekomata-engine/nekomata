# Live reload

`nekomata dev` applies your changes to the running game each time you save a file.
You can change the code while you play, without losing your progress. This chapter
says what a save does, and the few rules that make your code work with it.

```lua
local SPEED = 40 -- change this and save: the square changes speed where it is

function _init()
  State = { x = 0 }
end

function _update(dt)
  State.x = (State.x + SPEED * dt) % neko.GAME_W
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.rect_fill(State.x, 82, 16, 16, gfx.COLOR_GREEN)
end
```

## What a save does

**A `.lua` file, or anything in `data/`.** Nekomata runs the main script again, with
every file it `require`s, and uses the new `_update` and `_draw`. `State` and other
globals are kept, and `_init` does not run. Songs stop:
[start them from `_update`](songs.md). Other sounds go on.

If a file doesn't compile, nothing changes. The game keeps running the code from
before, and the error shows on the screen until you fix it.

**Art and sound.** The sprite sheet, images, palette, samples, music files, the
current shader, and the settings of the reverb and the delay are loaded again without
running your code. If a shader doesn't compile, the terminal shows the error and the
shader from before stays on. For a new `font.png`, or a change in `_config`, restart the game.

## Mutable state goes in `State`

Keep everything that changes while the game runs in one global table, by convention
`State`. Create it only in `_init`. `_init` runs once at the start and on
[Reset](#reset), so the table outlives a save.

A file's `local`s are made again on every save. A `local State` at the top of a file
would be a new, empty table after each save, and the running game would be lost.

That includes caches and counters inside **modules** (the files you `require`). Keep
functions and constants in a module, and its data in `State`:

```lua
-- enemy.lua
local Enemy = {}

-- Don't: `local next_id = 1` here goes back to 1 on every save.
function Enemy.spawn(x, y)
  State.next_enemy_id = (State.next_enemy_id or 0) + 1
  return { id = State.next_enemy_id, x = x, y = y }
end

return Enemy
```

Constants can stay `local` at the top of a file. They get the same value again on each
save, and a value you change applies at once. A module can be a
`local Foo = require("foo")` at the top of a file, or a global
`Foo = require("foo")` to use `Foo` in every file.

## Classes live in their own module

Put each class in a file of its own, and `return` it. A save then updates the table
that the module returned, and doesn't replace it: changed fields are copied in, removed
ones are cleared, and its metatable is replaced. Objects in `State` made with
`setmetatable(obj, Enemy)` call the new methods from the next frame on.

```lua
-- enemy.lua
local Enemy = {}
Enemy.__index = Enemy

function Enemy.new(x, y)
  return setmetatable({ x = x, y = y }, Enemy)
end

function Enemy:update(dt)
  self.x = self.x - 20 * dt -- change the speed and save: existing enemies follow
end

return Enemy
```

This works only for the table a module returns, and only for its own fields:

- A table inside it, such as `Enemy.stats = { hp = 3 }`, is replaced.
- A class in the main script, or in a table the module doesn't return, is a new table
  after each save. Objects already in `State` keep the old methods until you
  [reset](#reset).

## The top level of a file only declares things

The top level of a file runs again on each save. Put only what can be repeated there:
locals, functions, `require`s, and reading data (`neko.read_json`, `neko.read_text`).

Actions go in `_init` or in the other callbacks: playing a sound, setting a shader,
creating enemies. At the top level they would run on every save. A sound would play
again each time.

```lua
local LEVELS = neko.read_json("levels.json") -- reads: fine at the top
local START = require("instruments.start") -- reads too

-- Don't: `synth.sfx(START)` here would play on every save.

function _init()
  State = { level = 1 }
  synth.sfx(START) -- an action: runs once, and again on reset
  gfx.shader_set("crt")
end
```

## Adding a field to `State` mid-session

`_init` doesn't run on a save, so a field you add there doesn't exist yet in the
running game. Give it its first value where you use it:

```lua
function _update(dt)
  State.combo = State.combo or 0 -- a new field: there from the next save on
  if input.pressed(input.BTN1) then
    State.combo = State.combo + 1
  end
end
```

Or press F5 to [reset](#reset), which runs the new `_init`. No callback runs on a
reload.

## Closures stored in `State` go stale

A function in `State` stays the version from before the save: a save replaces the code
in your files, not the values in `State`. So store a name in `State`, and look the
function up by it each frame:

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

A [state machine](util.md) does this for you.

## Catching stray globals

Forgetting `local` makes a global by accident, such as `score` or `timer`.
lua-language-server finds these with its `lowercase-global` check: it marks every
lowercase global. So write the globals you mean to have with a capital, as in `State`.
Nekomata's own lowercase tables aren't marked, because `nekomata init` writes
`meta/nekomata.lua`, which declares them.

The check is on by default, at the level Information, and your code editor shows it as
a hint. On the command line, `lua-language-server --check` reports it only with
`--checklevel=Information`.

[`examples/hello_nekomata.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/hello_nekomata.lua)
and
[`examples/input.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/input.lua)
are small games written this way.

## Reset

A reset starts the game over without closing its window. Press **F5** (or **Ctrl+R**
or **Cmd+R**), or pick **Reset Game** in the pause menu. **Clear Save Data** there
deletes the save and then resets too.

Nekomata makes a new Lua state, runs your main script and its `require`s, then calls
`_config` and `_init`.

A reset clears:

- All of Lua: `State`, every other global, modules and `local`s, also the tables that
  [a save keeps](#classes-live-in-their-own-module).
- Pause menu items from `neko.menu_item`. Those added at the top level of a file or in
  `_init` come back.
- Running effects (`effect.flash`, `effect.screen_shake`, `effect.hitstop`,
  `effect.slow_mo`) and `neko.debug` rows.
- All sound of the synth: songs, sound effects, held notes, and what is left of the
  reverb and the delay.
- [Connections](connections.md), which all close.
- The pause menu, which closes, so that the new run isn't paused.

A reset keeps:

- `neko.elapsed`, which counts from when the program started. For a timer of one run,
  keep your own in `State`.
- Music from `music/` that is playing. Call `music.stop()` in `_init` for silence.
- What is saved on disk: save data (unless you picked **Clear Save Data**), volumes,
  the fullscreen setting, and the player's keys and gamepad buttons.
- Loaded files: `sprites.png`, images, samples and music.
- The window and every other [`_config`](game-loop.md#_config) setting.

To work on one part of the game, use `neko.IS_DEV` in `_init` to set `State` up for it.
Each reset then takes you right back there.

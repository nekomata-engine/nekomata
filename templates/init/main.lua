-- Live reload (`nekomata dev`) re-runs your files on every save and keeps
-- the game running. A few rules keep it working (the manual's "Writing
-- Reload-Friendly Scripts" has the details):
--
-- * Mutable state goes in `State`, a global set up in `_init`. That
--   includes caches and counters inside modules: a `local` re-binds on
--   every save, so modules hold no mutable state.
-- * The top level of a file only declares things: locals, functions,
--   `require`s, data reads. Actions (playing a sound or song, setting
--   a shader) go in `_init` or the callbacks, or they repeat on each save.
-- * To add a field to `State` mid-session, set it up where it's used:
--   `State.x = State.x or 0`. `_init` doesn't run again until F5 (reset).
-- * Functions stored in `State` keep their old code. Store a key (such as
--   a scene name) and look the function up by it.

-- The game's version. On GitHub, `nekomata init --github` adds a workflow
-- that releases each new one, but never one that ends in `-dev`.
local VERSION = "0.1.0-dev"

function _config()
  ---@type Nekomata.Config
  return { name = "Game", game_id = "com.nekomata.YOURGAMENAME" }
end

function _init()
  State = {}
end

function _update(dt)
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Nekomata!", 10, 10, gfx.COLOR_WHITE)
end

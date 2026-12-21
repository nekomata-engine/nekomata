-- Scene switching example: how to organize your game into multiple different scenes, like a main menu, gameplay, credits, etc.
-- Each scene is a machine state of a `util.state_machine`: a table returned
-- from a Lua file in ./scenes with optional `enter`, `exit`, `update(owner, dt)`
-- and `draw(owner)` callbacks. The machine's owner is the game's `State` table,
-- which keeps the current scene's name in `State.scene`: a live reload keeps
-- that name, and the edited scene runs on the next frame.
--
-- Switching scenes fades to black, swaps the scene at full black, then fades
-- back in. The fade is a black `gfx.rect_fill` over the whole screen whose
-- alpha follows a `util.ease` curve, driven by `dt`.

function _config()
  return { name = "Scene Switching" }
end

local scenes = util.state_machine({
  main_menu = require("scenes.main_menu"),
  gameplay = require("scenes.gameplay"),
}, { field = "scene" })

-- Seconds each half of the fade takes: to black, then back from it.
local FADE_TIME = 0.4

-- Starts a fade to the scene matching the passed in key. The scene swaps
-- once the screen is fully black.
function SwitchScene(key)
  assert(scenes.states[key], "scene not found: " .. key)
  -- The fade lives in `State` as plain data (the target's name, not its
  -- table) so a live reload keeps it going with the new code.
  State.fade = { to = key, phase = "out", t = 0 }
end

function _init()
  State = {}
  scenes:change(State, "main_menu")
  -- Start black and fade the first scene in.
  State.fade = { phase = "in", t = 0 }
end

-- Advances the fade by `dt`, swapping the scene at full black.
local function update_fade(dt)
  local fade = State.fade
  fade.t = fade.t + dt
  if fade.t < FADE_TIME then
    return
  end
  if fade.phase == "out" then
    scenes:change(State, fade.to)
    State.fade = { phase = "in", t = 0 }
  else
    State.fade = nil
  end
end

function _update(dt)
  if State.fade then
    -- The scene is frozen while fading (its update is skipped),
    -- so its input is ignored.
    update_fade(dt)
    return
  end
  scenes:update(State, dt)
end

-- The black overlay's opacity: 0 shows the scene, 1 is full black.
local function fade_alpha()
  local fade = State.fade
  if not fade then
    return 0
  end
  local p = util.ease.sine_in_out(math.min(fade.t / FADE_TIME, 1))
  if fade.phase == "out" then
    return p
  end
  return 1 - p
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  scenes:draw(State)
  local alpha = fade_alpha()
  if alpha > 0 then
    gfx.rect_fill(0, 0, neko.GAME_W, neko.GAME_H, gfx.COLOR_BLACK, alpha)
  end
end

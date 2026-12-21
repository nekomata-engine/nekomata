-- State machine example: one player run by two `util.state_machine`s at
-- once (see player.lua). `move` walks and jumps; `life` takes hits from the
-- spikes, knocks the player back, and after the third hit plays dying and
-- respawning. Both machines' states show under the hearts, and on the debug
-- overlay (~).
--
--   LEFT / RIGHT : walk
--   BTN1 (J / A) : jump

local Player = require("player")

local SPIKE_W, SPIKE_H = 16, 6

-- The spikes, as rects standing on the floor.
local function spikes()
  local top = neko.GAME_H - 16 - SPIKE_H
  return {
    { x = 60, y = top, w = SPIKE_W, h = SPIKE_H },
    { x = neko.GAME_W - 50, y = top, w = SPIKE_W, h = SPIKE_H },
  }
end

function _config()
  return { name = "State Machine" }
end

function _init()
  State = { player = Player.new(20) }
end

function _update(dt)
  State.player:update(dt, spikes())
  local move, life = State.player:state_names()
  neko.debug.set("move", move)
  neko.debug.set("life", life)
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(0, neko.GAME_H - 16, neko.GAME_W, 16, gfx.COLOR_DARK_GRAY)
  for _, s in ipairs(spikes()) do
    for i = 0, s.w - 4, 4 do
      gfx.tri_fill(s.x + i, s.y + s.h, s.x + i + 2, s.y, s.x + i + 4, s.y + s.h, gfx.COLOR_LIGHT_GRAY)
    end
  end
  State.player:draw()
  local move, life = State.player:state_names()
  gfx.text(move .. " / " .. life, 4, 12, gfx.COLOR_WHITE)
end

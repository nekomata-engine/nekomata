-- An iris wipe between two scenes, centred wherever you like.
-- J starts it.

local TIME = 0.6 -- seconds to close, and again to open
local FULL = 370 -- a radius that clears the screen from any corner
local COLORS = { gfx.COLOR_GREEN, gfx.COLOR_ORANGE }

function _init()
  State = { scene = 1, wipe = nil, x = 160, y = 90 }
end

function _update(dt)
  local t = neko.elapsed
  State.x = 160 + math.cos(t) * 90
  State.y = 90 + math.sin(t * 1.7) * 45

  if State.wipe then
    local before = State.wipe
    State.wipe = before + dt / TIME
    -- Fully closed: the moment to change what's on screen.
    if before < 1 and State.wipe >= 1 then State.scene = State.scene % #COLORS + 1 end
    if State.wipe >= 2 then State.wipe = nil end
  elseif input.pressed(input.BTN1) then
    State.wipe = 0
  end
end

-- Everything outside the circle, as one thick ring.
local function draw_iris(x, y, radius)
  gfx.circ_ex(x, y, radius + FULL / 2, FULL, gfx.COLOR_BLACK)
end

function _draw(_dt)
  gfx.clear(COLORS[State.scene])
  for x = 0, neko.GAME_W, 32 do
    gfx.line(x, 0, x - 60, neko.GAME_H, gfx.COLOR_WHITE, 0.4)
  end
  gfx.circ_fill(State.x, State.y, 8, gfx.COLOR_DARK_BLUE)
  gfx.text("J: next scene", 8, 8, gfx.COLOR_BLACK)

  if State.wipe then
    local open = math.abs(State.wipe - 1)
    draw_iris(State.x, State.y, FULL * open * open)
  end
end

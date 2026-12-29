-- One unit of load: a point is steered by a fixed formula of 20 additions and
-- multiplications (a subtraction counts as an addition) and one square root.
-- Nothing is drawn for it.
--
-- Exactly: a point is four numbers, its place (x, y) and its speed (vx, vy).
-- It starts at a random whole place, x from 0 to 319 and y from 0 to 179,
-- with a random whole vx and vy from -3 to 3. The sum of every x is set to 0
-- at the start of a frame. Then each point does this, in 64-bit numbers:
--
--   dx    = x - 160                                1 operation
--   dy    = y - 90                                 1
--   speed = square root of (vx * vx + vy * vy)     3, and the square root
--   grip  = 1.02 - 0.01 * speed                    2
--   vx    = vx * grip - dx * 0.001 - dy * 0.0001   5
--   vy    = vy * grip - dy * 0.001 + dx * 0.0001   5
--   x     = x + vx                                 1
--   y     = y + vy                                 1
--   sum   = sum + x                                1
--
-- The point is pulled to (160, 90) and a little sideways. `grip` speeds a slow
-- point up and slows a fast one down, so it ends up circling there, 53 to 74
-- away at a speed of 1.6 to 2.4, and never comes to rest or flies off. The new
-- x, y, vx, vy and the sum are kept after the frame, so no work can be left
-- out.

local Rng = require("rng")

local CENTER_X, CENTER_Y = 160, 90
local MAX_START_SPEED = 3 -- per frame, on each axis
local PULL = 0.001 -- of the distance, towards the center
local SWIRL = 0.0001 -- of the distance, sideways
local BOOST = 1.02 -- times the speed, for a point that stands still
local DRAG = 0.01 -- off that, for each 1 of speed

local LuaWork = {
  name = "Lua work",
  unit = "points",
  start_load = 1000,
}

local function new_point(rng)
  return {
    x = Rng.int(rng, 0, 2 * CENTER_X - 1),
    y = Rng.int(rng, 0, 2 * CENTER_Y - 1),
    vx = Rng.int(rng, -MAX_START_SPEED, MAX_START_SPEED),
    vy = Rng.int(rng, -MAX_START_SPEED, MAX_START_SPEED),
  }
end

function LuaWork.enter(data)
  data.points = {}
  data.sum = 0
end

function LuaWork.set_load(data, load)
  local points = data.points
  for i = #points + 1, load do
    points[i] = new_point(data.rng)
  end
  for i = #points, load + 1, -1 do
    points[i] = nil
  end
end

function LuaWork.update(data)
  local sqrt = math.sqrt
  local points = data.points
  local sum = 0
  for i = 1, #points do
    local point = points[i]
    local x, y, vx, vy = point.x, point.y, point.vx, point.vy
    local dx = x - CENTER_X
    local dy = y - CENTER_Y
    local speed = sqrt(vx * vx + vy * vy)
    local grip = BOOST - DRAG * speed
    vx = vx * grip - dx * PULL - dy * SWIRL
    vy = vy * grip - dy * PULL + dx * SWIRL
    x = x + vx
    y = y + vy
    sum = sum + x
    point.x, point.y, point.vx, point.vy = x, y, vx, vy
  end
  data.sum = sum
end

-- The readout is all there is to see.
function LuaWork.draw() end

return LuaWork

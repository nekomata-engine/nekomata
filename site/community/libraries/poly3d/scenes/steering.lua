-- Where the player steers, for every scene.

local Steering = {}

local function axis(minus, plus)
  return (input.held(plus) and 1 or 0) - (input.held(minus) and 1 or 0)
end

-- How far to the right and up, each from -1 to 1. A stick tilted halfway gives
-- half. Buttons give all of it, two at a time too.
---@return number right
---@return number up
function Steering.read()
  local x, y = input.stick(1)
  local farthest = math.max(math.abs(x), math.abs(y))
  -- A gamepad's d-pad holds the directions and leaves the stick at rest.
  if farthest == 0 then return axis(input.LEFT, input.RIGHT), axis(input.DOWN, input.UP) end
  -- A stick is round: its corner is only 0.7 to the right and 0.7 up.
  local stretch = math.sqrt(x * x + y * y) / farthest
  return x * stretch, -y * stretch
end

return Steering

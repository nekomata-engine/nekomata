-- The demo's steering, from a stick and from buttons.

local Expect = require("expect")
local Steering = require("scenes.steering")

local tests = {}

-- Fails unless the stick at `x, y` with these actions held steers `right, up`.
local function expect_steering(x, y, actions, right, up)
  local stick, held = input.stick, input.held
  ---@diagnostic disable: duplicate-set-field
  input.stick = function() return x, y end
  input.held = function(action) return actions[action] or false end
  ---@diagnostic enable: duplicate-set-field
  local got_right, got_up = Steering.read()
  input.stick, input.held = stick, held
  Expect.near(got_right, right)
  Expect.near(got_up, up)
end

tests["a stick tilted halfway steers half as much"] = function()
  expect_steering(0.5, 0, { [input.RIGHT] = true }, 0.5, 0)
  expect_steering(0, 0.25, { [input.DOWN] = true }, 0, -0.25)
end

tests["two keys at a time steer all the way in both directions"] = function()
  local corner = math.sqrt(0.5) -- what the engine makes of them
  expect_steering(corner, -corner, { [input.RIGHT] = true, [input.UP] = true }, 1, 1)
end

tests["a gamepad's d-pad steers while its stick rests"] = function()
  expect_steering(0, 0, { [input.LEFT] = true, [input.UP] = true }, -1, 1)
end

return tests

-- Plays the poly3d library's demo (demo.lua here) by pressing its buttons, for
-- test/poly3d.test.mjs. `nekomata check` draws each frame, and fails on the
-- first script error, such as a corner the engine refuses.

require("demo")

local DemoPlayer = require("demo_player")
local hold, press, wait_until = DemoPlayer.hold, DemoPlayer.press, DemoPlayer.wait_until

-- Puts one thing right ahead of the ship, and nothing else. A dart weaves, so it
-- gets one on each side.
local function meet(kind)
  State.things = {}
  for side = -3, 3, 3 do
    if side == 0 or kind == "dart" then
      local x = State.ship.x + side
      table.insert(State.things, { kind = kind, x = x, y = State.ship.y, z = 60, middle = x, roll = 0 })
    end
  end
end

local function fly()
  local ship = State.ship
  local x, y = ship.x, ship.y
  hold(input.RIGHT, input.UP)
  wait_until("the ship at the top right", function() return ship.x > x + 5 and ship.y > y + 4 end)
  hold(input.LEFT, input.DOWN)
  wait_until("the ship at the bottom left", function() return ship.x < x and ship.y < y - 3 end)
  hold()
  wait_until("the ship level again", function() return math.abs(ship.yaw) + math.abs(ship.pitch) < 0.01 end)

  meet("dart")
  local score = State.score
  hold(input.BTN1)
  wait_until("a dart shot", function() return State.score >= score + 100 end)
  hold()

  wait_until("the ship safe to hit", function() return State.safe <= 0 end)
  State.shield = 3
  meet("tower")
  wait_until("the crash", function() return State.shield == 2 end)
  meet("ring")
  wait_until("the repair", function() return State.shield == 3 end)

  while State.shield > 0 do
    wait_until("the ship safe to hit", function() return State.safe <= 0 end)
    local shield = State.shield
    meet("block")
    wait_until("one more crash", function() return State.shield < shield end)
  end
  wait_until("the end of the explosion", function() return State.safe <= 0 end)
  press(input.BTN1)
  assert(State.shield == 3 and State.score == 0, "a new flight starts")
end

-- Puts the player just before the start, on its last lap.
local function near_the_finish()
  local kart = State.karts[1]
  local track = require("scenes.track")
  kart.x, kart.z, kart.yaw = track[1][1], track[1][2] - 8, 0
  kart.at, kart.driven = #track - 0.5, #track * 3 - 0.5
end

local function race()
  local kart = State.karts[1]
  wait_until("the start", function() return State.time > 0 end)
  wait_until("the kart at full speed", function() return kart.speed > 40 end)
  hold(input.BTN1)
  wait_until("the boost", function() return kart.speed > 50 end)
  wait_until("its end", function() return kart.boost == 0 end)
  hold(input.DOWN)
  wait_until("the brakes", function() return kart.speed < 20 end)

  hold(input.RIGHT)
  wait_until("the turn to the right", function() return kart.yaw > 1 end)
  hold(input.LEFT)
  wait_until("the turn to the left", function() return kart.yaw < 0 end)
  hold()
  wait_until("the kart on the grass", function() return kart.is_off_road end)

  near_the_finish()
  wait_until("the finish", function() return kart.place ~= nil end)
  press(input.BTN1)
  assert(State.time < 0 and not State.karts[1].place, "a new race starts")
end

DemoPlayer.start(function()
  assert(State.scene == "flight")
  fly()
  press(input.BTN2)
  assert(State.scene == "race", "BTN2 goes to the race")
  race()
  press(input.BTN2)
  assert(State.scene == "flight", "and back to the flight")
  hold(input.RIGHT)
  wait_until("the ship at the right", function() return State.ship.x > 5 end)
end)

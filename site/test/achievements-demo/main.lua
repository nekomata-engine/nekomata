-- Plays the achievements library's demo (demo.lua here) by pressing its
-- buttons, for test/achievements.test.mjs. `nekomata check` draws each frame,
-- and fails on the first script error.

require("demo")

local DemoPlayer = require("demo_player")
local press, wait_until = DemoPlayer.press, DemoPlayer.wait_until

local function wait_for_popup(name)
  wait_until("the pop-up " .. tostring(name), function() return (State.popup or {}).name == name end)
end

DemoPlayer.start(function()
  local OK, UP, DOWN = input.BTN1, input.UP, input.DOWN

  press(DOWN, OK) -- beat a boss unhurt: two at once
  assert(State.book.counts.bosses_3 == 1, "the boss counts")
  wait_for_popup("First blood")
  wait_for_popup("Untouched")
  wait_for_popup(nil)
  assert(State.shop.unlocked.first_boss and State.shop.unlocked.untouched, "the shop has both")
  assert(State.shop.counts.bosses_3 == 1, "the shop has the count")

  press(DOWN, OK) -- the shop goes offline
  press(UP, UP, OK, OK) -- two more bosses
  wait_for_popup("Hunter")
  assert(State.shop.counts.bosses_3 == 1 and not State.shop.unlocked.bosses_3, "the shop missed the bosses")
  wait_for_popup(nil)
  press(UP, OK) -- restart the game, around the end of the menu
  assert(State.book.unlocked.bosses_3 and not State.shop.unlocked.bosses_3, "the save has it, the shop doesn't")

  press(UP, OK, DOWN, OK) -- the shop is back, and the game restarts
  assert(State.shop.unlocked.bosses_3 and State.shop.counts.bosses_3 == 3, "the shop caught up")
  for _ = 1, 10 do
    assert(not State.popup, "nothing is announced again")
    coroutine.yield()
  end
end)

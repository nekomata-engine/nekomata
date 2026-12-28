-- Plays the leaderboard library's demo (demo.lua here) by pressing its
-- buttons, and skips the pauses between connections, for test/leaderboard.test.mjs. `nekomata check` draws each frame,
-- and fails on the first script error. A real connection would be one: the demo
-- has no network access.

require("demo")

local pressed

local function press(...)
  for _, action in ipairs({ ... }) do
    pressed = action
    coroutine.yield()
    pressed = nil
    coroutine.yield()
  end
end

local function wait_until(what, done)
  for _ = 1, 300 do
    if done() then return end
    coroutine.yield()
  end
  error("never saw " .. what)
end

local function is_idle() return State.board.phase == "idle" end

local play = coroutine.wrap(function()
  local OK, UP, DOWN, LEFT, RIGHT = input.BTN1, input.UP, input.DOWN, input.LEFT, input.RIGHT
  ---@diagnostic disable-next-line: duplicate-set-field
  input.pressed = function(action) return action == pressed end
  local board = State.board
  wait_until("the list", function() return board.list and is_idle() end)
  assert(#board.list.entries == 10 and not board.list.own, "the list has ten entries, and none is the player's")

  press(OK) -- a run, then the question
  assert(State.scene == "question", "the first run asks")
  press(OK, UP, OK, OK, UP, UP, UP, OK, OK) -- yes, BAD
  wait_until("the refusal", function() return board.player.refused[1] == "BAD" and is_idle() end)
  assert(board.unsent, "the run waits for other letters")

  press(DOWN, OK, RIGHT, RIGHT, RIGHT, LEFT, RIGHT, OK)
  assert(State.scene == "picker" and State.was_refused, "the picker says that BAD is refused")
  press(DOWN, RIGHT, RIGHT, RIGHT, OK) -- AAD
  wait_until("the player's place", function() return board.posted and is_idle() end)
  assert(board.player.letters == "AAD" and board.list.own, "the player is on the list")

  press(DOWN, DOWN, OK) -- break the server
  board.pause = 0
  wait_until("the lost connection", function() return board.failed and is_idle() end)
  assert(not board.fresh, "the list is old")
  press(OK) -- repair it
  board.pause = 0
  wait_until("the list again", function() return board.fresh and is_idle() end)

  press(DOWN, OK) -- stop posting
  assert(board.player.waiting == "remove", "the entry has to go")
  wait_until("the removal", function() return not board.player.waiting and is_idle() end)
  assert(not board.player.posting and not board.list.own, "the player is off the list")
  print("played to the end")
  while true do coroutine.yield() end
end)

local update = _update

function _update(dt)
  play()
  update(dt)
end

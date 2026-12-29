-- Plays a library's demo by pressing its buttons. Start it once the demo has
-- been required, so it wraps the demo's `_update`.

local DemoPlayer = {}

local pressed
local held = {}

-- Presses each action in turn, for one frame.
function DemoPlayer.press(...)
  for _, action in ipairs({ ... }) do
    pressed = action
    coroutine.yield()
    pressed = nil
    coroutine.yield()
  end
end

-- Holds these actions down until the next call. Without any, it lets go.
function DemoPlayer.hold(...)
  held = {}
  for _, action in ipairs({ ... }) do held[action] = true end
end

function DemoPlayer.wait_until(what, done)
  for _ = 1, 300 do
    if done() then return end
    coroutine.yield()
  end
  error("never saw " .. what)
end

-- Runs `script` beside the demo, a frame at a time, then tells test/library.mjs
-- that it got to the end.
function DemoPlayer.start(script)
  local play = coroutine.wrap(function()
    ---@diagnostic disable-next-line: duplicate-set-field
    input.pressed = function(action) return action == pressed end
    ---@diagnostic disable-next-line: duplicate-set-field
    input.held = function(action) return action == pressed or held[action] or false end
    script()
    print("played to the end")
    while true do coroutine.yield() end
  end)
  local update = _update
  function _update(dt)
    play()
    update(dt)
  end
end

return DemoPlayer

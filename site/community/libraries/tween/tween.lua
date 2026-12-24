-- tween.lua: ease the numbers in a table towards new values.
--
--   Tween = require("tween")
--   Tween.to(list, player, 0.4, { x = 200, y = 60 }, { ease = "back_out" })
--   Tween.update(list, dt) -- in _update
--
-- `list` is a plain table you keep in State, so tweens survive live reload.
-- An `on_done` function is dropped by a reset, like any closure in State.

local Tween = {}

local BOUNCE = 7.5625

local function bounce_out(t)
  if t < 1 / 2.75 then return BOUNCE * t * t end
  if t < 2 / 2.75 then
    t = t - 1.5 / 2.75
    return BOUNCE * t * t + 0.75
  end
  if t < 2.5 / 2.75 then
    t = t - 2.25 / 2.75
    return BOUNCE * t * t + 0.9375
  end
  t = t - 2.625 / 2.75
  return BOUNCE * t * t + 0.984375
end

-- Every easing takes and returns 0..1. Add your own by name.
Tween.EASES = {
  linear = function(t) return t end,
  quad_in = function(t) return t * t end,
  quad_out = function(t) return 1 - (1 - t) ^ 2 end,
  quad_in_out = function(t) return t < 0.5 and 2 * t * t or 1 - (2 - 2 * t) ^ 2 / 2 end,
  cubic_in = function(t) return t ^ 3 end,
  cubic_out = function(t) return 1 - (1 - t) ^ 3 end,
  sine_in_out = function(t) return (1 - math.cos(math.pi * t)) / 2 end,
  back_in = function(t) return 2.70158 * t ^ 3 - 1.70158 * t * t end,
  back_out = function(t) return 1 + 2.70158 * (t - 1) ^ 3 + 1.70158 * (t - 1) ^ 2 end,
  elastic_out = function(t)
    if t == 0 or t == 1 then return t end
    return 2 ^ (-10 * t) * math.sin((t * 10 - 0.75) * 2 * math.pi / 3) + 1
  end,
  bounce_out = bounce_out,
}

-- Starts a tween of `target`'s fields to the values in `goals`. It replaces
-- a running tween of the same field, so nothing fights over one number.
-- `opts`: `ease` (a name, default "quad_out"), `delay` (seconds), `on_done`.
function Tween.to(list, target, duration, goals, opts)
  opts = opts or {}
  local ease = opts.ease or "quad_out"
  assert(Tween.EASES[ease], "no easing named " .. tostring(ease))
  for _, tw in ipairs(list) do
    if tw.target == target then
      for field in pairs(goals) do
        tw.goals[field] = nil
      end
    end
  end
  local copy = {}
  for field, value in pairs(goals) do
    copy[field] = value
  end
  table.insert(list, {
    target = target, duration = duration, goals = copy, ease = ease,
    time = -(opts.delay or 0), on_done = opts.on_done,
  })
end

function Tween.update(list, dt)
  local finished = {}
  for i = #list, 1, -1 do
    local tw = list[i]
    tw.time = tw.time + dt
    if tw.time >= 0 then
      if not tw.from then
        tw.from = {}
        for field in pairs(tw.goals) do
          tw.from[field] = tw.target[field]
        end
      end
      local t = tw.duration > 0 and math.min(tw.time / tw.duration, 1) or 1
      local k = Tween.EASES[tw.ease](t)
      for field, goal in pairs(tw.goals) do
        tw.target[field] = tw.from[field] + (goal - tw.from[field]) * k
      end
      if t >= 1 then
        table.remove(list, i)
        if tw.on_done then table.insert(finished, tw.on_done) end
      end
    end
  end
  -- After the loop, so a callback can start the next tween.
  for _, on_done in ipairs(finished) do
    on_done()
  end
end

return Tween

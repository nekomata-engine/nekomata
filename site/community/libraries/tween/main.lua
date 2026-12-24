-- The easings of tween.lua, side by side. J plays them again.

Tween = require("tween")

local NAMES = {}
for name in pairs(Tween.EASES) do
  table.insert(NAMES, name)
end
table.sort(NAMES)

local LEFT, RIGHT = 96, 300

local function play()
  for _, dot in ipairs(State.dots) do
    local goal = State.right and LEFT or RIGHT
    Tween.to(State.tweens, dot, 1.2, { x = goal }, { ease = dot.name })
  end
  State.right = not State.right
end

function _init()
  State = { tweens = {}, dots = {}, right = false, wait = 0 }
  for i, name in ipairs(NAMES) do
    State.dots[i] = { name = name, x = LEFT, y = 6 + i * 14 }
  end
  play()
end

function _update(dt)
  Tween.update(State.tweens, dt)
  State.wait = #State.tweens == 0 and State.wait + dt or 0
  if input.pressed(input.BTN1) or State.wait > 0.8 then play() end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  for i, dot in ipairs(State.dots) do
    local color = i % 2 == 0 and gfx.COLOR_PEACH or gfx.COLOR_PINK
    gfx.text(dot.name, 6, dot.y - 7, gfx.COLOR_LIGHT_GRAY)
    gfx.line(LEFT, dot.y, RIGHT, dot.y, gfx.COLOR_INDIGO)
    gfx.circ_fill(dot.x, dot.y, 4, color)
  end
end

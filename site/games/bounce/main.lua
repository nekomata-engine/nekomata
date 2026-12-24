-- Change a number, then press Run.
local CATS = 12
local SPEED = 90
local BACKGROUND = gfx.COLOR_DARK_PURPLE

function _init()
  State = { cats = {} }
  for i = 1, CATS do
    State.cats[i] = {
      x = math.random(0, 300),
      y = math.random(0, 160),
      vx = math.random(-SPEED, SPEED),
      vy = math.random(-SPEED, SPEED),
    }
  end
end

function _update(dt)
  for _, cat in ipairs(State.cats) do
    cat.x = cat.x + cat.vx * dt
    cat.y = cat.y + cat.vy * dt
    if cat.x < 0 or cat.x > 304 then cat.vx = -cat.vx end
    if cat.y < 0 or cat.y > 164 then cat.vy = -cat.vy end
    cat.x = util.clamp(cat.x, 0, 304)
    cat.y = util.clamp(cat.y, 0, 164)
  end
  if input.pressed(input.BTN1) then
    effect.screen_shake(0.3, 5)
    synth.sfx({ freq = 180, slide = 12, decay = 200 })
  end
end

function _draw(_dt)
  gfx.clear(BACKGROUND)
  for i, cat in ipairs(State.cats) do
    gfx.spr(i % 2 + 1, cat.x, cat.y)
  end
  gfx.text("J to shake", 8, 8, gfx.COLOR_PINK)
end

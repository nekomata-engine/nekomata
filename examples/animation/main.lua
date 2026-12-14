-- Animation example: a cat played by an animation player from the
-- animation file `animations/cat.lua`.
--
-- LEFT / RIGHT walk, BTN1 bonks, UP / DOWN change the playback speed.
-- Footsteps and the bonk are animation events: `update` returns them on
-- the frame they happen, and the game puffs dust for each one.

local Anims = require("animations.cat")

local WALK_SPEED = 40 -- pixels per second at speed 1
local PUFF_TIME = 0.3 -- seconds a dust puff lasts

function _config()
  return { name = "Animation" }
end

function _init()
  State = {
    cat = anim.player(Anims),
    x = 72,
    y = 60,
    face_left = false,
    puffs = {},
  }
end

local function puff(x, y)
  table.insert(State.puffs, { x = x, y = y, t = PUFF_TIME })
end

function _update(dt)
  local cat = State.cat

  if input.pressed(input.UP) then cat.speed = math.min(cat.speed * 2, 4) end
  if input.pressed(input.DOWN) then cat.speed = math.max(cat.speed / 2, 0.25) end

  local dir = 0
  if input.held(input.LEFT) then dir = dir - 1 end
  if input.held(input.RIGHT) then dir = dir + 1 end

  -- A bonk plays to its end before the cat walks or idles again.
  if input.pressed(input.BTN1) then
    cat:play("bonk", true)
  elseif cat.name ~= "bonk" or cat:done() then
    cat:play(dir ~= 0 and "walk" or "idle") -- no-op if already playing
  end

  if cat.name == "walk" then
    State.x = State.x + dir * WALK_SPEED * cat.speed * dt
    State.face_left = dir < 0
  end
  State.x = math.max(0, math.min(State.x, neko.GAME_W - neko.SPRITE_SIZE))

  for _, e in ipairs(cat:update(dt)) do
    if e == "step" then
      puff(State.x + neko.SPRITE_SIZE / 2, State.y + neko.SPRITE_SIZE)
    elseif e == "bonk" then
      puff(State.x, State.y)
      puff(State.x + neko.SPRITE_SIZE, State.y)
    end
  end

  for i = #State.puffs, 1, -1 do
    local p = State.puffs[i]
    p.t = p.t - dt
    if p.t <= 0 then table.remove(State.puffs, i) end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  for _, p in ipairs(State.puffs) do
    gfx.circ(p.x, p.y, 1 + (PUFF_TIME - p.t) * 10, gfx.COLOR_LIGHT_GRAY)
  end
  local cat = State.cat
  local spr = cat:spr()
  if spr then
    gfx.spr_ex(spr, State.x, State.y, State.face_left, false, 0, gfx.COLOR_TRUE_WHITE, 1)
  end
  gfx.text(cat.name .. " x" .. cat.speed, 4, 4, gfx.COLOR_WHITE)
end

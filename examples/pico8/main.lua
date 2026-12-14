-- Pico-8-flavored demo: requires the local `pico8` module to install
-- bare globals (cls, spr, btn, btnp, print, ...), then writes the rest
-- of the game in Pico-8 style. See pico8.lua for what's covered and
-- what's intentionally missing.
--
-- The world is three screens wide. `camera(x, y)` follows the ship and,
-- as in Pico-8, stays set until changed; `camera()` puts it back at the
-- origin for the HUD.

require "pico8"

local SPR = {
  CAT = 0,
  SHIP = 1,
  BULLET_LG = 2,
  BULLET_SM = 3,
}

-- Warm palette cycle for the ship's exhaust trail. Pico-8 color indices
-- (0-15) — the shim adds 1 when forwarding to nekomata's gfx layer.
local EXHAUST_COLORS = { 10, 9, 8, 4 } -- yellow, orange, red, brown

local WORLD_W = neko.GAME_W * 3

function _config()
  return { name = "Pico-8 flavor" }
end

function _init()
  State = {
    p = { x = 50, y = 80, spd = 200, face_left = false },
    count = 0,
    spin = 0,
    sparks = {},
    cam_x = 0,
  }
end

local function emit_spark()
  -- Ship is 16×16 and points up (top-down view), so the exhaust
  -- spawns at the bottom edge and trails downward.
  local tail_x = State.p.x + 6 + flr(rnd(4))
  local tail_y = State.p.y + 16
  State.sparks[#State.sparks + 1] = {
    x = tail_x,
    y = tail_y,
    vx = rnd(20) - 10,
    vy = 40 + rnd(40),
    life = 0.4 + rnd(0.3),
    color = EXHAUST_COLORS[1 + flr(rnd(#EXHAUST_COLORS))],
  }
end

function _update(dt)
  if btn(0) then
    State.p.x = State.p.x - State.p.spd * dt
    State.p.face_left = true
  end
  if btn(1) then
    State.p.x = State.p.x + State.p.spd * dt
    State.p.face_left = false
  end
  if btn(2) then
    State.p.y = State.p.y - State.p.spd * dt
  end
  if btn(3) then
    State.p.y = State.p.y + State.p.spd * dt
  end
  if btnp(4) then
    State.count += 1
  end

  State.p.x = mid(0, State.p.x, WORLD_W - 16)
  State.p.y = mid(0, State.p.y, neko.GAME_H - 16)
  State.spin = State.spin + dt * 0.25

  -- Centre the 16-wide ship, but never show past the world's edges.
  State.cam_x = mid(0, State.p.x + 8 - neko.GAME_W / 2, WORLD_W - neko.GAME_W)

  -- Two sparks per frame, then update positions and drop dead ones.
  emit_spark()
  emit_spark()
  for i = #State.sparks, 1, -1 do
    local s = State.sparks[i]
    s.x = s.x + s.vx * dt
    s.y = s.y + s.vy * dt
    s.life = s.life - dt
    if s.life <= 0 then
      table.remove(State.sparks, i)
    end
  end
end

function _draw(_dt)
  -- Pico-8 color literals (0-15) throughout — the shim adds 1 to map
  -- to nekomata's 1-based slots. This is the idiom a real Pico-8 cart
  -- would use, which is the whole point of the shim.
  cls(1) -- dark blue

  -- Everything up to the HUD is drawn in world coordinates.
  camera(State.cam_x, 0)

  -- Distance posts every 40 pixels, so the scroll is visible.
  for x = 0, WORLD_W, 40 do
    line(x, neko.GAME_H - 30, x, neko.GAME_H - 22, 13) -- lavender
    print(x, x + 2, neko.GAME_H - 30, 13)
  end

  -- Sprite from the spr example. Pico-8 is 0-based; pico8.lua adds 1.
  -- The flip args route through gfx.spr_ex when face_left is true.
  spr(SPR.CAT, 20, 30)
  spr(SPR.SHIP, State.p.x, State.p.y, nil, nil, State.p.face_left, false)
  spr(SPR.BULLET_SM, 20, 50)
  spr(SPR.BULLET_LG, 50, 50)

  -- Ship exhaust particle emitter. Each spark is one pixel via `pset`,
  -- Pico-8's single-pixel draw. The shim forwards pset to gfx.px.
  for _, s in ipairs(State.sparks) do
    pset(s.x, s.y, s.color)
  end

  -- Orbiting circle with a `line` crosshair through it. cos/sin take
  -- turns and sin is negated, exactly like Pico-8.
  local cx, cy = 280, 100
  line(cx - 22, cy, cx + 22, cy, 5)                  -- dark gray
  line(cx, cy - 22, cx, cy + 22, 5)
  circ(cx, cy, 18, 5)
  local px = cx + cos(State.spin) * 18
  local py = cy + sin(State.spin) * 18
  circfill(px, py, 3, 14)                            -- pink

  -- HUD in screen coordinates: rectfill (inclusive corners, Pico-8
  -- style) and a horizontal `line` separator below it.
  camera()
  rectfill(0, 0, neko.GAME_W - 1, 13, 0)            -- black
  line(0, 14, neko.GAME_W - 1, 14, 5)               -- dark gray
  print("pico-8 flavor", 2, 1, 15)                   -- peach
  print("count: " .. State.count, 200, 1, 10)        -- yellow
  print("wasd move, j fires", 2, neko.GAME_H - 12, 6) -- light gray
end

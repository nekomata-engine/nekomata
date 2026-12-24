-- Two short timers make a jump feel fair:
--   coyote: you can still jump for a moment after walking off a ledge
--   buffer: a press just before landing jumps as soon as you land
--
--   A / D: walk    J: jump

local COYOTE = 0.1
local BUFFER = 0.12
local GRAVITY = 700
local JUMP = 230
local WALK = 95
local SIZE = 12

local PLATFORMS = {
  { x = 0, y = 150, w = 110, h = 30 },
  { x = 145, y = 124, w = 60, h = 8 },
  { x = 235, y = 150, w = 85, h = 30 },
}

function _init()
  State = { x = 40, y = 100, vy = 0, coyote = 0, buffer = 0 }
end

function _update(dt)
  local s = State
  if input.held(input.LEFT) then s.x = s.x - WALK * dt end
  if input.held(input.RIGHT) then s.x = s.x + WALK * dt end
  s.x = util.clamp(s.x, 0, neko.GAME_W - SIZE)

  s.coyote = s.coyote - dt
  s.buffer = s.buffer - dt
  if input.pressed(input.BTN1) then s.buffer = BUFFER end

  local before = s.y
  s.vy = s.vy + GRAVITY * dt
  s.y = s.y + s.vy * dt
  for _, p in ipairs(PLATFORMS) do
    local over = s.x + SIZE > p.x and s.x < p.x + p.w
    if over and s.vy >= 0 and before + SIZE <= p.y and s.y + SIZE >= p.y then
      s.y, s.vy = p.y - SIZE, 0
      s.coyote = COYOTE
    end
  end

  if s.buffer > 0 and s.coyote > 0 then
    s.vy = -JUMP
    s.buffer, s.coyote = 0, 0
  end
  if s.y > neko.GAME_H then _init() end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  for _, p in ipairs(PLATFORMS) do
    gfx.rect_fill(p.x, p.y, p.w, p.h, gfx.COLOR_INDIGO)
    gfx.rect_fill(p.x, p.y, p.w, 3, gfx.COLOR_PINK)
  end
  -- Yellow while a jump would still work.
  local color = State.coyote > 0 and gfx.COLOR_YELLOW or gfx.COLOR_PEACH
  gfx.rect_fill(State.x, State.y, SIZE, SIZE, color)
  gfx.text("A / D walk, J jump", 8, 8, gfx.COLOR_WHITE)
end

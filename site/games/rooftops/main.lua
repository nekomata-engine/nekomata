-- Rooftops: the game on the website's front page. A nekomata hops from roof
-- to roof and collects lanterns. It plays itself until you press something.
--
--   BTN1 (J / A), space or a click: jump. Hold for a higher jump.

-- Try changing these.
local GRAVITY = 560
local JUMP = 215
local START_SPEED = 130 -- pixels a second
local TOP_SPEED = 260
local SPEED_UP = 4 -- how much faster it gets each second
local EARLY = 0.15 -- seconds a press before landing still counts
local LATE = 0.08 -- seconds a press after running off a roof still counts
local CAT_COLOR = gfx.COLOR_TRUE_WHITE -- a tint: gfx.COLOR_PINK, gfx.COLOR_BLUE...

local CAT_X = 72
local FIRST_ROOF_Y = 130
local SPR = neko.SPRITE_SIZE
local Jump = require("instruments.jump")
local Lantern = require("instruments.lantern")
local Fall = require("instruments.fall")

function _config()
  return { name = "Rooftops", touch_buttons = { input.BTN1 } }
end

local function add_roof(x, y, w)
  local roof = { x = x, y = y, w = w, lanterns = {}, windows = {} }
  for wx = 10, w - 14, 16 do
    for wy = 20, 100, 20 do
      if math.random() < 0.45 then table.insert(roof.windows, { x = wx, y = wy }) end
    end
  end
  table.insert(State.roofs, roof)
  return roof
end

-- Seconds a full jump lasts when it lands `drop` pixels lower.
local function air_time(drop)
  return (JUMP + math.sqrt(JUMP * JUMP + 2 * GRAVITY * drop)) / GRAVITY
end

-- Adds the next roof and its lanterns. It plans the run first: a full jump
-- at `speed` off the last roof's edge, a landing, and sometimes a second
-- jump. The lanterns lie on that path, so one run can take them all.
local function plan_roof()
  local last = State.roofs[#State.roofs]
  local edge = last.x + last.w
  local takeoff = edge - 16
  -- The speed the cat will have there, not the one it has now.
  local far = math.max(0, takeoff - State.scroll - CAT_X)
  local speed = math.min(math.sqrt(State.speed ^ 2 + 2 * SPEED_UP * far), TOP_SPEED)
  local x = edge + speed * (0.35 + math.random() * 0.2)
  local y = util.clamp(last.y + math.random(-24, 24), 100, 145)
  local landing = takeoff + speed * air_time(y - last.y)
  table.insert(State.jumps, takeoff)

  local lanterns, path_end = {}, landing
  local function along_jump(from, roof_y)
    for _, t in ipairs({ 0.24, 0.38, 0.52 }) do
      local height = JUMP * t - GRAVITY * t * t / 2
      table.insert(lanterns, { x = from + speed * t + 8, y = roof_y - 8 - height })
    end
  end
  local pattern = math.random(3)
  if pattern == 1 then -- over the gap
    along_jump(takeoff, last.y)
  elseif pattern == 2 then -- on the roof, after the landing
    for i = 1, 3 do
      path_end = landing + speed * 0.15 * i
      table.insert(lanterns, { x = path_end + 8, y = y - 10 })
    end
  else -- over the roof, for a second jump
    local again = landing + speed * 0.2
    along_jump(again, y)
    table.insert(State.jumps, again)
    path_end = again + speed * air_time(0)
  end

  -- Room to land and get ready for the next jump.
  local w = math.max(math.random(90, 170) * speed / START_SPEED, path_end + speed * 0.25 + 16 - x)
  local roof = add_roof(x, y, math.floor(w))
  for _, l in ipairs(lanterns) do
    table.insert(roof.lanterns, { x = l.x - x, y = l.y - y })
  end
end

local function start(demo)
  State = {
    demo = demo,
    best = State and State.best or 0,
    scroll = 0,
    speed = START_SPEED,
    y = FIRST_ROOF_Y - SPR,
    vy = 0,
    grounded = true,
    wants_jump = 0, -- time left to act on the last press
    can_jump = 0, -- time left to jump since the last roof
    score = 0,
    over = false,
    roofs = {},
    jumps = {}, -- where the planned run jumps; the demo follows it
    sparks = {},
    stars = {},
  }
  for _ = 1, 40 do
    table.insert(State.stars, { x = math.random(0, 319), y = math.random(0, 90), t = math.random() * 6 })
  end
  add_roof(-10, FIRST_ROOF_Y, 250)
end

function _init()
  math.randomseed(7)
  start(true)
end

local function jump_pressed()
  return input.pressed(input.BTN1) or input.key_pressed(input.KEY_SPACE)
    or input.mouse_pressed(input.MOUSE_LEFT)
end

local function jump_held()
  return input.held(input.BTN1) or input.key_held(input.KEY_SPACE)
    or input.mouse_held(input.MOUSE_LEFT)
end

-- The roof under world position `x`, if any.
local function roof_at(x)
  for _, r in ipairs(State.roofs) do
    if x >= r.x and x <= r.x + r.w then return r end
  end
end

local function hop()
  State.vy = -JUMP
  State.grounded = false
  State.wants_jump, State.can_jump = 0, 0
  if not State.demo then synth.sfx(Jump) end
end

local function burst(x, y)
  for i = 1, 8 do
    local v = util.vec_from_angle(i * math.pi / 4, 50)
    table.insert(State.sparks, { x = x, y = y, vx = v.x, vy = v.y, life = 0.4 })
  end
end

local function update_lanterns(roof)
  for i = #roof.lanterns, 1, -1 do
    local l = roof.lanterns[i]
    local x, y = roof.x + l.x, roof.y + l.y
    if util.vec_dist({ x = x, y = y }, { x = State.scroll + CAT_X + 8, y = State.y + 8 }) < 15 then
      table.remove(roof.lanterns, i)
      State.score = State.score + 1
      burst(x, y)
      if not State.demo then synth.sfx(Lantern) end
    end
  end
end

function _update(dt)
  local pressed = jump_pressed()
  if State.demo and pressed then
    start(false)
    return
  end
  if State.over then
    if pressed then start(false) end
    return
  end

  State.speed = math.min(State.speed + SPEED_UP * dt, TOP_SPEED)
  State.scroll = State.scroll + State.speed * dt
  local cat = State.scroll + CAT_X

  local last = State.roofs[#State.roofs]
  if last.x + last.w < State.scroll + 420 then plan_roof() end
  if State.roofs[1].x + State.roofs[1].w < State.scroll - 20 then table.remove(State.roofs, 1) end

  -- Either foot on a roof holds the cat up.
  local roof = roof_at(cat + 3) or roof_at(cat + 11)
  State.wants_jump = pressed and EARLY or State.wants_jump - dt
  State.can_jump = State.grounded and LATE or State.can_jump - dt
  local planned = State.jumps[1] and cat >= State.jumps[1]
  if planned then table.remove(State.jumps, 1) end
  if State.demo and planned or State.wants_jump > 0 and State.can_jump > 0 then
    hop()
  elseif not roof then
    State.grounded = false
  end
  if not State.grounded then
    local short = State.vy < 0 and not State.demo and not jump_held()
    local before = State.y
    State.vy = State.vy + GRAVITY * (short and 2.2 or 1) * dt
    State.y = State.y + State.vy * dt
    if roof and State.vy >= 0 and before + SPR <= roof.y + 5 and State.y + SPR >= roof.y then
      State.y, State.vy, State.grounded = roof.y - SPR, 0, true
    end
  end

  for _, r in ipairs(State.roofs) do
    update_lanterns(r)
  end
  for i = #State.sparks, 1, -1 do
    local s = State.sparks[i]
    s.x, s.y, s.life = s.x + s.vx * dt, s.y + s.vy * dt, s.life - dt
    if s.life <= 0 then table.remove(State.sparks, i) end
  end

  if State.y > neko.GAME_H + 10 then
    if State.demo then
      start(true)
      return
    end
    State.over = true
    State.best = math.max(State.best, State.score)
    effect.screen_shake(0.3, 4)
    effect.flash(0.1, gfx.COLOR_RED)
    synth.sfx(Fall)
  end
end

-- A row of far-off roofs, `depth` of the way to the horizon.
local function draw_skyline(depth, base, color, step)
  local offset = State.scroll * depth
  local first = math.floor(offset / step)
  for i = first, first + math.ceil(neko.GAME_W / step) + 1 do
    local h = (i * 37) % 34
    local x = i * step - offset
    gfx.rect_fill(x, base - h, step - 6, 180, color)
    gfx.tri_fill(x - 4, base - h, x + step - 2, base - h, x + (step - 6) / 2, base - h - 12, color)
  end
end

local function draw_roof(r)
  local x = r.x - State.scroll
  gfx.rect_fill(x + 4, r.y, r.w - 8, 180, gfx.COLOR_BLACK)
  for _, w in ipairs(r.windows) do
    gfx.rect_fill(x + w.x, r.y + w.y, 6, 9, gfx.COLOR_ORANGE)
    gfx.rect_fill(x + w.x, r.y + w.y, 6, 4, gfx.COLOR_YELLOW)
  end
  gfx.rect_fill(x, r.y, r.w, 3, gfx.COLOR_PINK)
  gfx.rect_fill(x, r.y + 3, r.w, 6, gfx.COLOR_RED)
  for tx = 4, r.w - 4, 8 do
    gfx.rect_fill(x + tx, r.y + 5, 2, 6, gfx.COLOR_DARK_PURPLE)
  end
  for _, l in ipairs(r.lanterns) do
    local lx, ly = x + l.x, r.y + l.y + math.sin(neko.elapsed * 3 + l.x) * 2
    gfx.circ_fill(lx, ly, 9, gfx.COLOR_ORANGE, 0.25)
    gfx.rect_fill(lx - 2, ly - 6, 4, 12, gfx.COLOR_DARK_PURPLE)
    gfx.circ_fill(lx, ly, 5, gfx.COLOR_ORANGE)
    gfx.rect_fill(lx - 1, ly - 3, 3, 6, gfx.COLOR_YELLOW)
  end
end

local function centered(text, y, color)
  gfx.text(text, math.floor((neko.GAME_W - neko.measure_text(text)) / 2), y, color)
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  for _, s in ipairs(State.stars) do
    local on = math.sin(neko.elapsed * 2 + s.t) > -0.4
    gfx.px(s.x, s.y, on and gfx.COLOR_WHITE or gfx.COLOR_INDIGO)
  end
  gfx.circ_fill(232, 62, 44, gfx.COLOR_PEACH, 0.15)
  gfx.circ_fill(232, 62, 36, gfx.COLOR_PEACH)
  gfx.circ_fill(222, 52, 6, gfx.COLOR_WHITE)
  gfx.circ_fill(246, 70, 9, gfx.COLOR_WHITE)
  draw_skyline(0.15, 118, gfx.COLOR_INDIGO, 46)
  draw_skyline(0.35, 142, gfx.COLOR_DARK_PURPLE, 62)

  for _, r in ipairs(State.roofs) do
    draw_roof(r)
  end
  for _, s in ipairs(State.sparks) do
    gfx.rect_fill(s.x - State.scroll, s.y, 2, 2, gfx.COLOR_YELLOW)
  end

  -- Trotting is a one-pixel bob; the cat tips up as it rises.
  local bob = State.grounded and math.floor(State.scroll / 10) % 2 or 0
  local tilt = State.grounded and 0 or util.clamp(State.vy / 900, -0.25, 0.25)
  gfx.spr_ex(1, CAT_X, State.y - bob, true, false, tilt, CAT_COLOR, 1)

  if State.demo then
    centered("tap, click or press J", 10, gfx.COLOR_WHITE)
  else
    gfx.text(tostring(State.score), 8, 6, gfx.COLOR_YELLOW)
  end
  if State.over then
    gfx.rect_fill(90, 66, 140, 48, gfx.COLOR_BLACK)
    centered(State.score .. " lanterns, best " .. State.best, 74, gfx.COLOR_WHITE)
    centered("jump to try again", 92, gfx.COLOR_PINK)
  end
end

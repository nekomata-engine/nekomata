-- A race on a Mode 7 track, as on the consoles of the early nineties: the
-- island is one image lying flat, and the karts and trees are pictures that
-- stand on it. Three laps against three others. The kart drives by itself: you
-- steer, brake and boost.

local Hud = require("scenes.hud")
local Poly3D = require("poly3d")
local Sound = require("scenes.sound")
local Steering = require("scenes.steering")
local TRACK = require("scenes.track")

local Race = {}

local LAPS = 3
local TOP_SPEED = 42      -- units per second
local TURN = 2.1          -- how fast a kart turns, in radians per second
local ROAD = 10           -- from the middle of the road to its edge
local COAST = 108         -- from the middle of the island to where karts stop
local KART_SIZE = 2.6     -- its picture's height, which makes the player's 32 pixels high
local EYE_BACK, EYE_UP = 12, 5.5

local HAZE, DARK_RED = 26, 30 -- in palette.png, after the 16 colors with names
local FOG = { color = HAZE, from = 60, to = 210 }

-- The karts are the sprites 1 to 36: four times nine views, from behind to
-- the front, each turned a little more to the right.
local VIEWS = 9
local PUFF, WATER, BUSH = 37, 38, 39

local ISLAND = Poly3D.floor(256, 256, { picture = "track" })
local SEA = Poly3D.floor(1200, 1200, { picture = WATER }, 16)
local ISLAND_PLACE, SEA_PLACE = {}, { y = -0.4 }

-- LuaJIT has `math.atan2`, and Lua 5.5 has it as `math.atan`.
---@diagnostic disable-next-line: deprecated
local atan2 = math.atan2 or math.atan

------------------------------------------------------------------- the track

-- How far around the track a place is, as a number of points of TRACK, and how
-- far from the middle of the road.
local function on_track(x, z)
  local best, at = math.huge, 0
  for i, from in ipairs(TRACK) do
    local to = TRACK[i % #TRACK + 1]
    local dx, dz = to[1] - from[1], to[2] - from[2]
    local part = util.clamp(((x - from[1]) * dx + (z - from[2]) * dz) / (dx * dx + dz * dz), 0, 1)
    local off_x, off_z = x - from[1] - dx * part, z - from[2] - dz * part
    local off = off_x * off_x + off_z * off_z
    if off < best then best, at = off, i - 1 + part end
  end
  return at, math.sqrt(best)
end

-- The other way around: the place `side` units to the right of the road's middle.
local function track_place(at, side)
  local i = math.floor(at) % #TRACK
  local from, to = TRACK[i + 1], TRACK[(i + 1) % #TRACK + 1]
  local dx, dz = to[1] - from[1], to[2] - from[2]
  local length = math.sqrt(dx * dx + dz * dz)
  local part = at % 1
  return from[1] + dx * part + dz / length * side, from[2] + dz * part - dx / length * side
end

-- Palms and bushes beside the road, wherever there is room.
local TREES = {}
for i = 1, #TRACK * 2 do
  local side = (i % 2 == 0 and 1 or -1) * (15 + i * 7 % 11)
  local x, z = track_place(i / 2, side)
  local _, off = on_track(x, z)
  if off > ROAD + 3 and math.abs(x) < COAST and math.abs(z) < COAST then
    table.insert(TREES, { x = x, z = z, is_palm = i % 3 > 0, scale = 0.9 + i % 4 * 0.1 })
  end
end

-- The gate over the start: two posts, and a checkered beam between them.
local GATE = {}
do
  local post = Poly3D.box(1.2, 9, 1.2, gfx.COLOR_RED, DARK_RED)
  local white = Poly3D.box(2, 2.4, 1, gfx.COLOR_WHITE, gfx.COLOR_LIGHT_GRAY)
  local black = Poly3D.box(2, 2.4, 1, gfx.COLOR_DARK_BLUE, gfx.COLOR_BLACK)
  local x, z = TRACK[1][1], TRACK[1][2]
  for side = -1, 1, 2 do table.insert(GATE, { mesh = post, x = x + side * 12, y = 4.5, z = z }) end
  for i = -5, 5 do table.insert(GATE, { mesh = i % 2 == 0 and white or black, x = x + i * 2, y = 8, z = z }) end
end

-------------------------------------------------------------------- the race

function Race.start()
  State = {
    scene = "race",
    karts = {}, puffs = {},
    time = -3,             -- the race starts at 0
    bumped = 1, grass = 0, -- seconds since the last bump, and to the next sound of the grass
    eye = { x = 0, y = EYE_UP, z = 0, pitch = -0.2, yaw = 0 }, -- the 3D camera
  }
  -- Two rows of two behind the line. The player is the first kart, in the last place.
  for i = 1, 4 do
    local x, z = TRACK[1][1] + (i % 2 == 0 and 4 or -4), TRACK[1][2] - 16 + i * 3
    local at = on_track(x, z)
    State.karts[i] = {
      x = x, y = 0, z = z, yaw = 0, speed = 0,
      boost = 1,              -- how much is left
      turn = 0,               -- from -1, all to the left, to 1
      at = at,                -- where it is on the track
      driven = at - #TRACK,   -- the same, but it goes on after a lap
      views = (i - 1) * VIEWS -- its sprites come after this one
    }
  end
  Sound.start(nil) -- the music starts with the race
end

local function lap_of(kart)
  return math.floor(kart.driven / #TRACK) + 1
end

-- 1 for the kart in front. Once it has finished, its place stays.
local function place_of(kart)
  if kart.place then return kart.place end
  local place = 1
  for _, other in ipairs(State.karts) do
    if other.place or other.driven > kart.driven then place = place + 1 end
  end
  return place
end

-- Moves a kart. `steer` goes from -1 to 1, and `push` multiplies its top speed.
local function drive(kart, steer, push, dt)
  local at, off = on_track(kart.x, kart.z)
  -- From the last point to the first is one step ahead, not a lap back.
  local step = (at - kart.at) % #TRACK
  kart.driven = kart.driven + (step > #TRACK / 2 and step - #TRACK or step)
  kart.at = at

  kart.is_off_road = off > ROAD
  local top = TOP_SPEED * push * (kart.is_off_road and 0.45 or 1) * (1 - math.abs(kart.turn) * 0.12)
  kart.speed = util.approach(kart.speed, top, (kart.speed > top and 45 or 20) * dt)
  kart.turn = util.lerp(kart.turn, steer, math.min(dt * 9, 1))
  kart.yaw = kart.yaw + kart.turn * TURN * math.min(kart.speed / 15, 1) * dt
  kart.x = util.clamp(kart.x + math.sin(kart.yaw) * kart.speed * dt, -COAST, COAST)
  kart.z = util.clamp(kart.z + math.cos(kart.yaw) * kart.speed * dt, -COAST, COAST)
end

-- Which way to steer to a place a bit ahead on the track.
local function steer_along(kart, side)
  local x, z = track_place(kart.at + 1.5, side)
  local dx, dz = x - kart.x, z - kart.z
  local sin, cos = math.sin(kart.yaw), math.cos(kart.yaw)
  local ahead, right = dx * sin + dz * cos, dx * cos - dz * sin
  return util.clamp(right / math.max(ahead, 1) * 3, -1, 1)
end

local function drive_player(kart, dt)
  local steer, up = Steering.read()
  local was_boosting = kart.is_boosting
  kart.is_boosting = input.held(input.BTN1) and kart.boost > 0
  if kart.is_boosting and not was_boosting and kart.boost > 0.05 then Sound.play("fx_boost") end
  kart.boost = util.clamp(kart.boost + (kart.is_boosting and -0.6 or 0.12) * dt, 0, 1)
  -- With up and down both held, `up` is 0, and the kart still brakes.
  local brake = input.held(input.DOWN) and (up < 0 and -up or 1) or 0
  drive(kart, steer, util.lerp(kart.is_boosting and 1.4 or 1, 0.3, brake), dt)
end

-- Rivals keep to their own side of the road, and wait a little for a player who
-- fell behind.
local function drive_rival(kart, i, dt)
  local lead = kart.driven - State.karts[1].driven
  drive(kart, steer_along(kart, (i - 2.5) * 3), util.clamp(0.97 + i * 0.01 - lead * 0.02, 0.85, 1.04), dt)
end

-- Pushes a kart out of a round thing, and returns whether it was in there.
local function push_out(kart, from, size)
  local dx, dz = kart.x - from.x, kart.z - from.z
  local distance = math.sqrt(dx * dx + dz * dz)
  if distance >= size or distance == 0 then return false end
  kart.x, kart.z = from.x + dx / distance * size, from.z + dz / distance * size
  return true
end

-- Two karts can touch for many frames, which is one bump.
local function play_bump(name)
  if State.bumped < 0.25 then return end
  State.bumped = 0
  Sound.play(name)
end

local function bump(kart)
  for _, other in ipairs(State.karts) do
    if other ~= kart and push_out(kart, other, 2.4) then
      kart.speed = kart.speed * 0.97
      if kart == State.karts[1] or other == State.karts[1] then play_bump("fx_bump") end
    end
  end
  for _, tree in ipairs(TREES) do
    if push_out(kart, tree, 1.8) then
      if kart == State.karts[1] and kart.speed > 8 then play_bump("fx_hit") end
      kart.speed = math.min(kart.speed, 8)
    end
  end
end

-- What is heard all the time: the player's engine, which is higher the faster it
-- goes, and the grass under the wheels.
local function update_engine(kart, dt)
  local speed = kart.speed / TOP_SPEED
  Sound.hold("fx_engine", kart.place and 0 or 0.55 + speed * 0.35, 0, 65 + speed * 75)
  State.grass = State.grass - dt
  if kart.is_off_road and kart.speed > 5 and not kart.place and State.grass <= 0 then
    State.grass = 0.11
    Sound.play("fx_grass", 0.5 + math.random() * 0.3, math.random() - 0.5)
  end
end

-- The three beats before the start, and the start, an octave higher.
local function count_down(before, now)
  if now < 0 and math.ceil(-now) ~= math.ceil(-before) then
    Sound.play("fx_count")
  elseif before < 0 and now >= 0 then
    Sound.play("fx_count", 1, 0, 1046.5)
    Sound.set_music("race")
  end
end

local LAST_LAP_ROW = 2 -- of songs/race.lua, where it gets faster

local function play_finish(kart)
  Sound.set_music("finish", kart.place == 1 and 0 or 1)
end

local function update_puffs(dt)
  for _, kart in ipairs(State.karts) do
    if kart.speed > 10 and (kart.is_boosting or kart.is_off_road) and math.random() < 25 * dt then
      table.insert(State.puffs, { x = kart.x + math.random() - 0.5, y = 0, z = kart.z + math.random() - 0.5, scale = 0.4 })
    end
  end
  for i = #State.puffs, 1, -1 do
    local puff = State.puffs[i]
    puff.y, puff.scale = puff.y + 2 * dt, puff.scale + 2 * dt
    if puff.scale > 1.2 then table.remove(State.puffs, i) end
  end
end

-- The viewer follows the player, and turns a little later.
local function update_eye(dt)
  local eye, kart = State.eye, State.karts[1]
  eye.yaw = util.lerp(eye.yaw, kart.yaw, math.min(dt * 5, 1))
  eye.x, eye.z = kart.x - math.sin(eye.yaw) * EYE_BACK, kart.z - math.cos(eye.yaw) * EYE_BACK
end

function Race.update(dt)
  -- The first frame shows a 3, so it counts from just before it.
  count_down(State.time == -3 and -3.01 or State.time, State.time + dt)
  State.time, State.bumped = State.time + dt, State.bumped + dt
  local player = State.karts[1]
  if State.time > 0 then
    for i, kart in ipairs(State.karts) do
      if i == 1 and not kart.place then drive_player(kart, dt) else drive_rival(kart, i, dt) end
      bump(kart)
      if lap_of(kart) > LAPS and not kart.place then
        kart.place, kart.time = place_of(kart), State.time
        if kart == player then play_finish(kart) end
      end
    end
    if lap_of(player) == LAPS and State.row == 0 then Sound.set_music("race", LAST_LAP_ROW) end
  end
  if player.place and input.pressed(input.BTN1) then Race.start() end
  update_engine(player, dt)
  update_puffs(dt)
  update_eye(dt)
end

--------------------------------------------------------------------- drawing

-- The sky turns with the viewer: its picture is a quarter of the way around.
local function draw_sky()
  local eye = State.eye
  local _, horizon = Poly3D.to_screen(eye, eye.x + math.sin(eye.yaw) * 100000, eye.y, eye.z + math.cos(eye.yaw) * 100000)
  gfx.clear(FOG.color)
  local band = math.ceil(horizon / 8)
  for i = 0, 7 do gfx.rect_fill(0, i * band, neko.GAME_W, band, gfx.COLOR_BLUE, 1 - i / 8) end
  local w, h = gfx.img_size("hills")
  if not w then return end
  local x = -math.floor(eye.yaw / (math.pi / 2) * w) % w
  gfx.img("hills", x - w, horizon - h + 1)
  gfx.img("hills", x, horizon - h + 1)
end

-- Picks the view of a kart that fits the side it's seen from.
local function draw_kart(kart)
  local eye = State.eye
  local seen_from = atan2(kart.x - eye.x, kart.z - eye.z)
  -- 0 from behind, and up to pi on both sides. In a turn it slides a bit more.
  local angle = (kart.yaw + kart.turn * 0.3 - seen_from + math.pi) % (2 * math.pi) - math.pi
  local view = math.floor(math.abs(angle) / math.pi * (VIEWS - 1) + 0.5)
  Poly3D.billboard(kart.views + view + 1, kart, KART_SIZE, nil, angle < 0)
end

local function draw_scene()
  Poly3D.begin(State.eye, FOG)
  SEA_PLACE.x, SEA_PLACE.z = State.time % 16, math.sin(State.time)
  Poly3D.draw(SEA, SEA_PLACE)
  Poly3D.draw(ISLAND, ISLAND_PLACE)
  for _, part in ipairs(GATE) do Poly3D.draw(part.mesh, part) end
  for _, tree in ipairs(TREES) do
    if tree.is_palm then Poly3D.billboard("palm", tree, 10) else Poly3D.billboard(BUSH, tree, 3) end
  end
  for _, kart in ipairs(State.karts) do draw_kart(kart) end
  for _, puff in ipairs(State.puffs) do Poly3D.billboard(PUFF, puff, 2) end
  return Poly3D.finish()
end

local function draw_map(left, top, size)
  local function dot(x, z, radius, color)
    gfx.rect_fill(left + (x / 256 + 0.5) * size - radius, top + (0.5 - z / 256) * size - radius, radius * 2, radius * 2, color)
  end
  for _, point in ipairs(TRACK) do dot(point[1], point[2], 1, gfx.COLOR_WHITE) end
  local colors = { gfx.COLOR_RED, gfx.COLOR_BLUE, gfx.COLOR_YELLOW, gfx.COLOR_GREEN }
  for i = 4, 1, -1 do dot(State.karts[i].x, State.karts[i].z, 2, colors[i]) end
end

local PLACES = { "1st", "2nd", "3rd", "4th" }

local function draw_hud()
  local player, time = State.karts[1], State.time
  local place = PLACES[place_of(player)]
  Hud.text(place, 6, 2, gfx.COLOR_YELLOW, 2)
  Hud.text(("LAP %d/%d"):format(util.clamp(lap_of(player), 1, LAPS), LAPS), 6, 24, gfx.COLOR_WHITE)
  draw_map(neko.GAME_W - 58, 28, 54)
  gfx.rect_fill(6, 38, 52, 6, gfx.COLOR_BLACK)
  gfx.rect_fill(7, 39, 50 * player.boost, 4, player.is_boosting and gfx.COLOR_WHITE or gfx.COLOR_ORANGE)

  local boost = Hud.button(input.BTN1)
  if player.place then
    Hud.centered(place .. " PLACE", 50, gfx.COLOR_YELLOW, 2)
    Hud.centered(("%.1f seconds"):format(player.time), 74, gfx.COLOR_WHITE)
    Hud.centered(boost .. " to race again", 88, gfx.COLOR_WHITE)
  elseif time < 0 then
    Hud.centered(tostring(math.ceil(-time)), 40, gfx.COLOR_YELLOW, 3)
    -- On the road, in two lines that fit between the touch buttons.
    Hud.centered(boost .. " to boost", 136, gfx.COLOR_WHITE)
    Hud.centered(Hud.stick() .. " to steer and brake", 150, gfx.COLOR_WHITE)
  elseif time < 1 then
    Hud.centered("GO!", 40, gfx.COLOR_GREEN, 3)
  end
end

function Race.draw()
  draw_sky()
  local triangles = draw_scene()
  draw_hud()
  return triangles
end

return Race

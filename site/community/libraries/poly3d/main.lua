-- poly3d.lua at work: a small space flight. Shoot the red darts, and
-- keep clear of the towers. A ring repairs one hit.
--
-- The ship stays at z = 0, and the world comes towards it.

Poly3D = require("poly3d")

local SPEED = 45          -- units per second
local FAR = 170           -- where things appear, hidden in the fog
local GAP = 20            -- between one thing and the next
local TILE, ROWS = 20, 10 -- of the ground
local SHOT_SPEED, SHOT_TIME = 170, 0.13
local SAFE_TIME = 1.5     -- after a hit, in seconds

-- The sky from top to bottom. The fog has its last color, so that far things
-- come out of the horizon.
local SKY = { gfx.COLOR_DARK_BLUE, gfx.COLOR_DARK_PURPLE, gfx.COLOR_PINK, gfx.COLOR_PEACH }
local FOG = { color = gfx.COLOR_PEACH, from = 30, to = 155 }

---------------------------------------------------------------------- meshes

-- An eight-sided ring: its front, its outside and its inside.
local function ring(outer, inner, depth)
  local mesh = { points = {}, faces = {} }
  for i = 0, 7 do
    local angle = (i + 0.5) / 8 * 2 * math.pi
    local x, y = math.sin(angle), math.cos(angle) -- clockwise from the top
    for _, point in ipairs({ { outer, 0 }, { inner, 0 }, { outer, depth }, { inner, depth } }) do
      table.insert(mesh.points, { x * point[1], y * point[1], point[2] })
    end
    local a, b = i * 4, (i + 1) % 8 * 4 -- this corner's four points, and the next one's
    table.insert(mesh.faces, { a + 1, b + 1, b + 2, a + 2, color = gfx.COLOR_YELLOW })
    table.insert(mesh.faces, { a + 3, b + 3, b + 1, a + 1, color = gfx.COLOR_ORANGE })
    table.insert(mesh.faces, { a + 2, b + 2, b + 4, a + 4, color = gfx.COLOR_BROWN })
  end
  return mesh
end

-- One row of the ground, in two colors.
local function ground_row()
  local mesh = { points = {}, faces = {} }
  for i = -8, 8 do
    table.insert(mesh.points, { i * TILE, 0, 0 })
    table.insert(mesh.points, { i * TILE, 0, TILE })
    local n = #mesh.points
    local color = i % 2 == 0 and gfx.COLOR_DARK_BLUE or gfx.COLOR_DARK_PURPLE
    if i < 8 then table.insert(mesh.faces, { n, n + 2, n + 1, n - 1, color = color }) end
  end
  return mesh
end

-- Everything in State names its mesh, so a mesh you change here changes at once.
local MESHES = {
  ship = {
    both_sides = true, -- the wings have no thickness
    points = {
      { 0, 0, 3.4 }, { 0, 1, -1.4 }, { -0.9, -0.2, -1.4 }, { 0.9, -0.2, -1.4 }, -- body
      { -0.4, 0, 1 }, { -3.2, -0.6, -1.8 }, { -0.7, 0, -1.2 },                  -- left wing
      { 0.4, 0, 1 }, { 3.2, -0.6, -1.8 }, { 0.7, 0, -1.2 },                     -- right wing
      { -1.7, -0.2, -0.4 }, { -2.2, 1.3, -2 }, { -1.7, -0.2, -1.5 },            -- left fin
      { 1.7, -0.2, -0.4 }, { 2.2, 1.3, -2 }, { 1.7, -0.2, -1.5 },               -- right fin
    },
    faces = {
      { 1, 2, 3, color = gfx.COLOR_LIGHT_GRAY }, { 1, 4, 2, color = gfx.COLOR_INDIGO },
      { 1, 3, 4, color = gfx.COLOR_DARK_GRAY }, { 2, 4, 3, color = gfx.COLOR_WHITE },
      { 5, 7, 6, color = gfx.COLOR_WHITE }, { 8, 9, 10, color = gfx.COLOR_LIGHT_GRAY },
      { 11, 12, 13, color = gfx.COLOR_BLUE }, { 14, 15, 16, color = gfx.COLOR_BLUE },
    },
  },
  flame = {
    points = { { 0, 0.6, -1.5 }, { 0.5, 0, -1.5 }, { -0.5, 0, -1.5 }, { 0, 0.2, -4 } },
    faces = {
      { 1, 2, 4, color = gfx.COLOR_YELLOW }, { 3, 1, 4, color = gfx.COLOR_YELLOW }, { 2, 3, 4, color = gfx.COLOR_ORANGE },
    },
  },
  dart = {
    both_sides = true,
    points = { { 0, 0, -2.4 }, { -2.2, 0.3, 1.4 }, { 0, 0.8, 1 }, { 2.2, 0.3, 1.4 }, { 0, -0.8, 1 } },
    faces = {
      { 1, 2, 3, color = gfx.COLOR_RED }, { 1, 3, 4, color = gfx.COLOR_ORANGE },
      { 1, 4, 5, color = gfx.COLOR_DARK_PURPLE }, { 1, 5, 2, color = gfx.COLOR_DARK_PURPLE },
    },
  },
  shard = {
    both_sides = true,
    points = { { -0.5, -0.3, 0 }, { 0, 0.6, 0 }, { 0.5, -0.3, 0 } },
    faces = { { 1, 2, 3, color = gfx.COLOR_ORANGE } },
  },
  ring = ring(4, 3.2, 1),
  tower = Poly3D.box(6, 18, 6, gfx.COLOR_INDIGO, gfx.COLOR_DARK_GRAY, gfx.COLOR_WHITE),
  block = Poly3D.box(12, 9, 8, gfx.COLOR_INDIGO, gfx.COLOR_DARK_GRAY, gfx.COLOR_WHITE),
  shot = Poly3D.box(0.2, 0.2, 4, gfx.COLOR_GREEN),
}
local GROUND = ground_row()

-- What comes towards the ship: how far it reaches to each side of its middle.
local KINDS = {
  tower = { width = 3, height = 9, depth = 3 },
  block = { width = 6, height = 4.5, depth = 4 },
  dart = { width = 2, height = 0.8, depth = 2 },
  ring = { width = 3, height = 3, depth = 1 },
}

------------------------------------------------------------------------ game

function _config()
  return { name = "Poly3D", game_id = "engine.nekomata.poly3d" }
end

local function add_thing(z)
  local roll = math.random()
  local kind = roll < 0.3 and "tower" or roll < 0.45 and "block" or roll < 0.75 and "dart" or "ring"
  local stands = kind == "tower" or kind == "block"
  local y = stands and KINDS[kind].height or math.random(4, 11)
  local x = math.random(-14, 14)
  table.insert(State.things, { kind = kind, x = x, y = y, z = z, middle = x, roll = 0 })
end

local function start()
  State = {
    ship = { x = 0, y = 6, z = 0, pitch = 0, yaw = 0, roll = 0 },
    eye = { x = 0, y = 8, z = -13, pitch = -0.06, zoom = 210 }, -- the 3D camera
    things = {}, shots = {}, shards = {},
    time = 0, flown = 0, score = 0, shield = 3,
    safe = 0, reload = 0, -- seconds left
  }
  for z = 90, FAR, GAP do add_thing(z) end
end

_init = start

local function explode(at, speed)
  for _ = 1, 14 do
    table.insert(State.shards, {
      x = at.x, y = at.y, z = at.z, pitch = 0, yaw = 0, scale = 1 + math.random(),
      vx = math.random(-12, 12), vy = math.random(-6, 14), vz = math.random(-12, 12) + speed,
      left = 0.5 + math.random() * 0.5,
    })
  end
end

local function hit_ship()
  if State.safe > 0 then return end
  State.shield, State.safe = State.shield - 1, SAFE_TIME
  if State.shield == 0 then explode(State.ship, 10) end
end

-- 1, 0 or -1 for two opposite buttons.
local function axis(minus, plus)
  return (input.held(plus) and 1 or 0) - (input.held(minus) and 1 or 0)
end

local function update_ship(dt)
  local ship, eye = State.ship, State.eye
  local right, up = axis(input.LEFT, input.RIGHT), axis(input.DOWN, input.UP)
  -- The ship leans into a turn, and flies where its nose points.
  local ease = math.min(dt * 7, 1)
  ship.yaw = util.lerp(ship.yaw, right * 0.45, ease)
  ship.roll = util.lerp(ship.roll, right * 0.7, ease)
  ship.pitch = util.lerp(ship.pitch, up * 0.4, ease)
  ship.x = util.clamp(ship.x + ship.yaw * 48 * dt, -15, 15)
  ship.y = util.clamp(ship.y + ship.pitch * 40 * dt, 1.2, 15)
  eye.x = util.lerp(eye.x, ship.x * 0.8, ease)
  eye.y = util.lerp(eye.y, ship.y * 0.75 + 3.5, ease)

  if input.held(input.BTN1) and State.reload <= 0 then
    State.reload = SHOT_TIME
    table.insert(State.shots, { x = ship.x, y = ship.y, z = 3, pitch = ship.pitch * 0.3, yaw = ship.yaw * 0.3 })
  end
end

-- Whether `at`, which is `size` wide, touches a thing.
local function touches(at, size, thing)
  local kind = KINDS[thing.kind]
  return math.abs(at.x - thing.x) < kind.width + size
    and math.abs(at.y - thing.y) < kind.height + size / 2
    and math.abs(at.z - thing.z) < kind.depth + 1.5
end

local function update_shots(dt)
  for i = #State.shots, 1, -1 do
    local shot = State.shots[i]
    shot.x = shot.x + math.sin(shot.yaw) * SHOT_SPEED * dt
    shot.y = shot.y + math.sin(shot.pitch) * SHOT_SPEED * dt
    shot.z = shot.z + SHOT_SPEED * dt
    local is_gone = shot.z > FAR * 0.7
    for _, thing in ipairs(State.things) do
      if thing.kind ~= "ring" and touches(shot, 0.6, thing) then
        is_gone = true
        if thing.kind == "dart" then
          thing.is_done = true
          State.score = State.score + 100
          explode(thing, -SPEED / 2)
        end
      end
    end
    if is_gone then table.remove(State.shots, i) end
  end
end

local function update_things(dt)
  for i = #State.things, 1, -1 do
    local thing = State.things[i]
    thing.z = thing.z - SPEED * dt
    if thing.kind == "dart" then
      thing.z = thing.z - SPEED * 0.4 * dt
      thing.roll = math.sin(State.time * 2 + thing.middle)
      thing.x = thing.middle - thing.roll * 3
    elseif thing.kind == "ring" then
      thing.roll = State.time
    end
    if State.shield > 0 and not thing.is_done and touches(State.ship, thing.kind == "ring" and 0 or 1.2, thing) then
      thing.is_done = true
      if thing.kind == "ring" then
        State.score = State.score + 50
        State.shield = math.min(State.shield + 1, 3)
      else
        explode(thing, 0)
        hit_ship()
      end
    end
    -- A ring that was missed would fill the screen on its way past the viewer.
    local is_past = thing.z < (thing.kind == "ring" and -4 or -16)
    if thing.is_done or is_past then table.remove(State.things, i) end
  end
end

local function update_shards(dt)
  for i = #State.shards, 1, -1 do
    local shard = State.shards[i]
    shard.x, shard.y, shard.z = shard.x + shard.vx * dt, shard.y + shard.vy * dt, shard.z + shard.vz * dt
    shard.pitch, shard.yaw = shard.pitch + 9 * dt, shard.yaw + 7 * dt
    shard.left = shard.left - dt
    if shard.left <= 0 then table.remove(State.shards, i) end
  end
end

function _update(dt)
  State.time, State.safe, State.reload = State.time + dt, State.safe - dt, State.reload - dt
  local before = math.floor(State.flown / GAP)
  State.flown = State.flown + SPEED * dt
  if math.floor(State.flown / GAP) > before then add_thing(FAR) end
  if State.shield > 0 then
    update_ship(dt)
  elseif State.safe <= 0 and input.pressed(input.BTN1) then
    start()
  end
  update_shots(dt)
  update_things(dt)
  update_shards(dt)
end

--------------------------------------------------------------------- drawing

-- One color runs into the next, four pixels at a time.
local function draw_sky()
  local _, horizon = Poly3D.to_screen(State.eye, State.eye.x, State.eye.y, 100000)
  gfx.clear(FOG.color)
  local band = 4
  local steps = math.ceil(horizon / band)
  for i = 0, steps - 1 do
    local at = i / steps * (#SKY - 1)
    local n = math.floor(at)
    local y = horizon - (steps - i) * band
    gfx.rect_fill(0, y, neko.GAME_W, band, SKY[n + 1])
    gfx.rect_fill(0, y, neko.GAME_W, band, SKY[n + 2], at - n)
  end
  local sun_x, sun_y = Poly3D.to_screen(State.eye, 300, 190, 1000)
  if sun_x and sun_y then
    gfx.circ_fill(sun_x, sun_y, 17, gfx.COLOR_PEACH, 0.5)
    gfx.circ_fill(sun_x, sun_y, 13, gfx.COLOR_WHITE)
  end
end

local row = {}
local shadow = {}
local FLATTEN = Poly3D.combine(Poly3D.scale(1, 0, 1), Poly3D.move(0, 0.1, 0))

local function draw_scene()
  Poly3D.begin(State.eye, FOG)

  -- Every second row is one tile to the side, which makes a checkerboard.
  local passed = math.floor(State.flown / TILE)
  for i = -1, ROWS - 2 do
    row.x = (passed + i) % 2 * TILE - TILE / 2
    row.z = i * TILE - State.flown % TILE
    Poly3D.draw(GROUND, row)
  end

  for _, thing in ipairs(State.things) do Poly3D.draw(MESHES[thing.kind], thing) end
  for _, shot in ipairs(State.shots) do Poly3D.draw(MESHES.shot, shot) end
  for _, shard in ipairs(State.shards) do Poly3D.draw(MESHES.shard, shard) end

  local is_blinking = State.safe > 0 and State.safe % 0.2 < 0.1
  if State.shield > 0 then
    Poly3D.draw(MESHES.ship, State.ship, is_blinking and gfx.COLOR_RED or nil)
    if State.time % 0.1 < 0.07 then Poly3D.draw(MESHES.flame, State.ship) end
    -- Its shadow is the same mesh, pressed flat on the ground.
    Poly3D.combine(Poly3D.place(State.ship, shadow), FLATTEN, shadow)
    Poly3D.draw(MESHES.ship, shadow, gfx.COLOR_BLACK)
  end
  return Poly3D.finish()
end

-- Two squares in front of the ship show where its shots go.
local function draw_aim()
  local ship = State.ship
  for distance = 30, 70, 40 do
    local x, y = Poly3D.to_screen(State.eye,
      ship.x + math.sin(ship.yaw * 0.3) * distance, ship.y + math.sin(ship.pitch * 0.3) * distance, distance)
    local size = 280 / distance
    if x and y then gfx.rect(x - size, y - size, size * 2, size * 2, gfx.COLOR_GREEN) end
  end
end

local function centered(text, y, color)
  local x = (neko.GAME_W - neko.measure_text(text)) / 2
  gfx.text(text, x + 1, y + 1, gfx.COLOR_BLACK)
  gfx.text(text, x, y, color)
end

local function draw_hud(triangles)
  gfx.text("SCORE " .. State.score, 6, 2, gfx.COLOR_WHITE)
  local count = triangles .. " triangles"
  gfx.text(count, neko.GAME_W - neko.measure_text(count) - 6, 2, gfx.COLOR_LIGHT_GRAY)
  for i = 1, 3 do
    gfx.rect_fill(6 + (i - 1) * 16, 168, 14, 6, i <= State.shield and gfx.COLOR_GREEN or gfx.COLOR_DARK_GRAY)
  end

  local fire = input.mapping_for(input.BTN1) or "button 1"
  if State.shield == 0 then
    centered("GAME OVER", 60, gfx.COLOR_YELLOW)
    centered(fire .. " to fly again", 78, gfx.COLOR_WHITE)
  elseif State.time < 5 then
    local stick = input.last_source() == input.SOURCE_GAMEPAD and "Left stick" or "WASD"
    centered(stick .. " to fly, " .. fire .. " to shoot", 150, gfx.COLOR_WHITE)
  end
end

function _draw(_dt)
  draw_sky()
  local triangles = draw_scene()
  if State.shield > 0 then draw_aim() end
  draw_hud(triangles)
end

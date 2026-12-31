-- An old temple to walk through, as in the first 3D games on a CD. Find the
-- three crystals, and the gate opens.
--
-- The whole place comes from the map below: its walls, floor and ceiling are
-- one mesh, with a picture on each face. Draw another map to get another place.

local Hud = require("scenes.hud")
local Poly3D = require("poly3d")
local Sound = require("scenes.sound")
local STATUE = require("models.cat") -- a mesh in a file of its own

local Room = {}

local MAP = {
  "###########",
  "####.C.####", -- C: the golden cat
  "####f.f####", -- f: a fire
  "#####G#####", -- G: the gate
  "#*.#f.f#.f#", -- *: a crystal
  "#..#...#..#",
  "#.........#",
  "#x.#...#..#", -- x: a crate
  "#.f#o.o#x.#", -- o: a pillar
  "#..#f.f#.*#",
  "#*x##@#####", -- @: where you start, looking up the map
  "###########",
}

local CELL = 8          -- one character of the map, in units. The walls are as high
local EYE = 3.8         -- how high the viewer's eyes are
local BODY = 1.7        -- how close they get to a wall. Below 1.6, one could see through it
local WALK, TURN = 13, 2.3 -- units and radians per second
local STRIDE = 7        -- from one step to the next
local REACH = 3         -- how close to a crystal it's yours

-- How far something solid reaches from the middle of its cell.
local SOLID = { ["#"] = CELL / 2, G = CELL / 2, C = 2, o = 1.5, x = 1.5, f = 0.8 }

-- The sprites, and the colors in palette.png for this scene.
local CRATE, BLOCK, FIRE = 40, 41, 42 -- a fire has three frames
local FOAM, NIGHT = 32, 48
-- The light on a wall, from close to a fire to far from all of them. As a tint, it
-- multiplies the colors of the picture.
local LIGHTS = { gfx.COLOR_WHITE, gfx.COLOR_PEACH, 44, 45, 46, 47 }
local FOG = { color = NIGHT, from = 24, to = 76 }

-------------------------------------------------------------------- the place

local function cell_at(column, row)
  return MAP[row] and MAP[row]:sub(column, column) or "#"
end

-- Calls `visit` with each cell of the map: its character, and its middle.
local function each_cell(visit)
  for row = 1, #MAP do
    for column = 1, #MAP[row] do visit(cell_at(column, row), column * CELL, -row * CELL, column, row) end
  end
end

-- What stands around, by its character in the map.
local THINGS = {}
each_cell(function(kind, x, z)
  THINGS[kind] = THINGS[kind] or {}
  table.insert(THINGS[kind], { x = x, y = 0, z = z })
end)

local function light_at(x, z)
  local nearest = math.huge
  for _, fire in ipairs(THINGS.f) do
    nearest = math.min(nearest, math.sqrt((x - fire.x) ^ 2 + (z - fire.z) ^ 2))
  end
  return LIGHTS[util.clamp(math.floor(nearest / 5) + 1, 1, #LIGHTS)]
end

-- Adds a square of the place as four faces, each a quarter of the picture, so
-- that the light changes in small steps. It starts at the picture's top left, at
-- x, y, z. `right` and `down` go from there along its edges.
local function add_square(mesh, picture, x, y, z, right, down)
  for i = 0, 1 do
    for j = 0, 1 do
      local n = #mesh.points
      local uv = {}
      for _, corner in ipairs({ { 0, 0 }, { 1, 0 }, { 1, 1 }, { 0, 1 } }) do
        local u, v = (i + corner[1]) / 2, (j + corner[2]) / 2
        table.insert(uv, u)
        table.insert(uv, v)
        table.insert(mesh.points, {
          x + right[1] * u + down[1] * v,
          y + right[2] * u + down[2] * v,
          z + right[3] * u + down[3] * v,
        })
      end
      local a, c = mesh.points[n + 1], mesh.points[n + 3]
      local light = light_at((a[1] + c[1]) / 2, (a[3] + c[3]) / 2)
      table.insert(mesh.faces, { n + 1, n + 2, n + 3, n + 4, picture = picture, uv = uv, color = light })
    end
  end
end

-- The pictures of the walls. Some are rarer than others.
local WALLS = { "wall", "wall_moss", "wall", "wall_cat", "wall", "wall_moss", "wall" }

local function temple()
  local mesh = { points = {}, faces = {} }
  local h, down = CELL / 2, { 0, -CELL, 0 }
  each_cell(function(kind, x, z, column, row)
    if kind == "#" then return end
    add_square(mesh, "slabs", x - h, 0, z + h, { CELL, 0, 0 }, { 0, 0, -CELL })
    add_square(mesh, "slabs", x - h, CELL, z - h, { CELL, 0, 0 }, { 0, 0, CELL })
    -- A wall on each side that has a # beside it. One step to that side is dx, dz.
    for _, side in ipairs({ { 0, 1 }, { 1, 0 }, { 0, -1 }, { -1, 0 } }) do
      local dx, dz = side[1], side[2]
      if cell_at(column + dx, row - dz) == "#" then
        local picture = WALLS[(column * 3 + row * 5 + dx) % #WALLS + 1]
        add_square(mesh, picture, x + (dx - dz) * h, CELL, z + (dz + dx) * h, { dz * CELL, 0, -dx * CELL }, down)
      end
    end
  end)
  return mesh
end

local TEMPLE, TEMPLE_PLACE = temple(), {}
local GATE = Poly3D.wall(CELL, CELL, { picture = "gate" })
local PILLAR = Poly3D.box(3, CELL, 3, { picture = "pillar" })
local CRATE_BOX = Poly3D.box(3, 3, 3, { picture = CRATE })
local ALTAR = Poly3D.box(4, 2, 4, { picture = BLOCK, uv = { 0, 0, 2, 0, 2, 1, 0, 1 } }, nil, { picture = "slabs" })
local CRYSTAL = {
  points = { { 0, 1.5, 0 }, { 0, -1.5, 0 }, { 0, 0, -0.8 }, { 0.8, 0, 0 }, { 0, 0, 0.8 }, { -0.8, 0, 0 } },
  faces = {
    { 1, 4, 3, color = gfx.COLOR_WHITE }, { 1, 5, 4, color = gfx.COLOR_BLUE },
    { 1, 6, 5, color = FOAM }, { 1, 3, 6, color = gfx.COLOR_BLUE },
    { 2, 3, 4, color = gfx.COLOR_BLUE }, { 2, 4, 5, color = gfx.COLOR_INDIGO },
    { 2, 5, 6, color = gfx.COLOR_BLUE }, { 2, 6, 3, color = gfx.COLOR_INDIGO },
  },
}

-- The boxes have their middle at their place, so these stand higher.
for _, pillar in ipairs(THINGS.o) do pillar.y, pillar.light = CELL / 2, light_at(pillar.x, pillar.z) end
for i, crate in ipairs(THINGS.x) do crate.y, crate.yaw, crate.light = 1.5, i * 0.05, light_at(crate.x, crate.z) end
local CAT = THINGS.C[1]
local ALTAR_PLACE, STATUE_PLACE = { x = CAT.x, y = 1, z = CAT.z }, { x = CAT.x, y = 2, z = CAT.z, scale = 0.27 }

------------------------------------------------------------------------ game

function Room.start()
  local start, gate = THINGS["@"][1], THINGS.G[1]
  State = {
    scene = "room",
    eye = { x = start.x, y = EYE, z = start.z, yaw = 0 }, -- the 3D camera
    ahead = 0, sideways = 0, turn = 0,                    -- the speeds, from -1 to 1
    walked = 0, time = 0,
    gate = { x = gate.x, y = 0, z = gate.z - CELL / 2 },
    crystals = {}, found = 0,
    message = nil, message_time = 0,
  }
  for _, place in ipairs(THINGS["*"]) do
    table.insert(State.crystals, { x = place.x, y = 3, z = place.z, yaw = 0 })
  end
  Sound.start("temple")
end

local function say(message)
  State.message, State.message_time = message, 4
end

-- Whether a viewer at x, z would be too close to something solid.
local function is_blocked(x, z)
  local column, row = math.floor(x / CELL + 0.5), math.floor(-z / CELL + 0.5)
  for r = row - 1, row + 1 do
    for c = column - 1, column + 1 do
      local kind = cell_at(c, r)
      local reach = SOLID[kind]
      local is_open = kind == "G" and State.gate.y > EYE + 1
      if reach and not is_open and math.abs(x - c * CELL) < reach + BODY and math.abs(z + r * CELL) < reach + BODY then
        return true
      end
    end
  end
  return false
end

-- 1, 0 or -1 for two opposite buttons.
local function axis(minus, plus)
  return (input.held(plus) and 1 or 0) - (input.held(minus) and 1 or 0)
end

local function update_viewer(dt)
  local eye = State.eye
  local ahead, across, ease = axis(input.DOWN, input.UP), axis(input.LEFT, input.RIGHT), math.min(dt * 10, 1)
  local is_sidestep = input.held(input.BTN1)
  State.ahead = util.lerp(State.ahead, ahead, ease)
  State.sideways = util.lerp(State.sideways, is_sidestep and across or 0, ease)
  State.turn = util.lerp(State.turn, is_sidestep and 0 or across, ease)

  eye.yaw = eye.yaw + State.turn * TURN * dt
  local sin, cos = math.sin(eye.yaw), math.cos(eye.yaw)
  local x = eye.x + (sin * State.ahead + cos * State.sideways) * WALK * dt
  local z = eye.z + (cos * State.ahead - sin * State.sideways) * WALK * dt
  -- One axis after the other, so that you slide along a wall.
  if not is_blocked(x, eye.z) then eye.x = x end
  if not is_blocked(eye.x, z) then eye.z = z end

  -- The head goes up and down with the steps.
  local steps = math.floor(State.walked / STRIDE)
  State.walked = State.walked + math.max(math.abs(State.ahead), math.abs(State.sideways)) * WALK * dt
  eye.y = EYE + math.sin(State.walked / STRIDE * 2 * math.pi) * 0.12
  if math.floor(State.walked / STRIDE) > steps then
    Sound.play("fx_footstep", 0.7 + math.random() * 0.3, steps % 2 == 0 and -0.15 or 0.15)
  end
end

local function is_near(place, distance)
  local dx, dz = place.x - State.eye.x, place.z - State.eye.z
  return dx * dx + dz * dz < distance * distance
end

local function update_crystals(dt)
  for i, crystal in ipairs(State.crystals) do
    crystal.yaw, crystal.y = State.time * 2, 3 + math.sin(State.time * 3 + i) * 0.3
    if not crystal.is_found and is_near(crystal, REACH) then
      crystal.is_found = true
      State.found = State.found + 1
      say(State.found == #State.crystals and "The gate opens!" or "You found a crystal")
      Sound.play("fx_crystal")
    end
  end
end

-- The gate goes up once all crystals are found.
local function update_gate(dt)
  local gate, top = State.gate, CELL - 0.5
  local is_moving = State.found == #State.crystals and gate.y < top
  Sound.hold("fx_stone", is_moving and 0.8 or 0)
  if not is_moving then return end
  gate.y = math.min(gate.y + 3 * dt, top)
  if gate.y == top then Sound.play("fx_thud") end
end

-- One sound for all fires: it comes from the nearest one, and only from close by.
local function update_fires()
  local eye = State.eye
  local nearest, pan = math.huge, 0
  for _, fire in ipairs(THINGS.f) do
    local dx, dz = fire.x - eye.x, fire.z - eye.z
    local distance = math.sqrt(dx * dx + dz * dz)
    if distance < nearest then
      nearest = distance
      pan = (dx * math.cos(eye.yaw) - dz * math.sin(eye.yaw)) / math.max(distance, 1) * 0.7
    end
  end
  Sound.hold("fx_fire", util.clamp(1.1 - nearest / 24, 0, 1), pan)
end

function Room.update(dt)
  State.message_time = State.message_time - dt
  if State.end_time then
    if input.pressed(input.BTN1) then Room.start() end
    return
  end
  State.time = State.time + dt
  update_viewer(dt)
  update_crystals(dt)
  update_gate(dt)
  update_fires()
  if is_near(CAT, 7) then
    State.end_time = State.time
    Sound.set_music("golden_cat")
  end
end

--------------------------------------------------------------------- drawing

local function draw_scene()
  Poly3D.begin(State.eye, FOG)
  Poly3D.draw(TEMPLE, TEMPLE_PLACE)
  for _, pillar in ipairs(THINGS.o) do Poly3D.draw(PILLAR, pillar, pillar.light) end
  for _, crate in ipairs(THINGS.x) do Poly3D.draw(CRATE_BOX, crate, crate.light) end
  Poly3D.draw(ALTAR, ALTAR_PLACE)
  Poly3D.draw(STATUE, STATUE_PLACE)
  Poly3D.draw(GATE, State.gate)
  for i, fire in ipairs(THINGS.f) do
    Poly3D.billboard(FIRE + math.floor(neko.elapsed * 9 + i) % 3, fire, 4)
  end
  for _, crystal in ipairs(State.crystals) do
    if not crystal.is_found then Poly3D.draw(CRYSTAL, crystal) end
  end
  return Poly3D.finish()
end

local function draw_hud()
  Hud.text(("CRYSTALS %d/%d"):format(State.found, #State.crystals), 6, 2, FOAM)
  local button = Hud.button(input.BTN1)
  if State.end_time then
    Hud.centered("The golden cat!", 40, gfx.COLOR_YELLOW, 2)
    Hud.centered(("Found in %.1f seconds"):format(State.end_time), 64, gfx.COLOR_WHITE)
    Hud.centered(button .. " to play again", 84, gfx.COLOR_WHITE)
  elseif State.message_time > 0 then
    Hud.centered(State.message, 40, gfx.COLOR_YELLOW)
  elseif State.time < 6 then
    Hud.centered("Find three crystals to open the gate", 28, gfx.COLOR_WHITE)
    Hud.centered(Hud.stick() .. " to walk and turn, " .. button .. " to step sideways", 42, gfx.COLOR_WHITE)
  end
end

function Room.draw()
  gfx.clear(NIGHT)
  local triangles = draw_scene()
  draw_hud()
  return triangles
end

return Room

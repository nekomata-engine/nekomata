-- NEKOMATA demoscene demo: a solid cube with a cat on every side, rainbow
-- boxes that fly behind and in front of it, a starfield, and a rasterbar.
-- The cube, the boxes and the title are all made of one thing, a box, and
-- `gfx.tri_batch` draws every box in one call. No textures: each tile of
-- the cube is two flat triangles, so its pattern can move.
-- examples/cube shows the same call in its simplest form.

local LOOP = 5 -- seconds until everything is back where it started
local TAU = 2 * math.pi

-- The viewer is at 0, 0, 0. x goes right, y goes down, z goes away.
local ZOOM = 180 -- pixels per unit, at a distance of 1
local CX, CY = neko.GAME_W / 2, 100
local CUBE_Z = 5
local CUBE_SIZE = 1.1 -- from its middle to the middle of a side
local LIGHT = { 0.3, 0.6, 0.74 } -- where the light goes: right, down and away

-- Each color with the one it has in the shade.
local RAINBOW = {
  { gfx.COLOR_RED,    gfx.COLOR_DARK_PURPLE },
  { gfx.COLOR_ORANGE, gfx.COLOR_BROWN },
  { gfx.COLOR_YELLOW, gfx.COLOR_ORANGE },
  { gfx.COLOR_GREEN,  gfx.COLOR_DARK_GREEN },
  { gfx.COLOR_BLUE,   gfx.COLOR_DARK_BLUE },
  { gfx.COLOR_PINK,   gfx.COLOR_DARK_PURPLE },
  { gfx.COLOR_PEACH,  gfx.COLOR_INDIGO },
}

-- What every side of the cube shows: nekomata's cat, from docs/cat. The
-- rainbow runs through the dots, a frame around it.
local CAT = {
  "....................",
  "....................",
  ".. f            f ..",
  "..fff m      m fff..",
  "..fkf mm    mm fkf..",
  ".. f  mmm  mmm  f ..",
  ".. a  maammaam  a ..",
  ".. am meoaaoem ma ..",
  "..  a aeoaaoea a  ..",
  "..  a maaccaam a  ..",
  ".. am  mcnncm  ma ..",
  ".. a    mccm    a ..",
  "..am   maccam   ma..",
  "..a    maccam    a..",
  "..am  maaccaam  ma..",
  ".. am maaooaam ma ..",
  "..  mamccaaccmam  ..",
  "..    mccmmccm    ..",
  "....................",
  "....................",
}
local CAT_COLORS = {
  [" "] = { gfx.COLOR_DARK_BLUE, gfx.COLOR_BLACK },
  o = { gfx.COLOR_DARK_BLUE, gfx.COLOR_BLACK },   -- pupils and mouth
  a = { gfx.COLOR_ORANGE, gfx.COLOR_BROWN },      -- coat
  m = { gfx.COLOR_BROWN, gfx.COLOR_DARK_PURPLE }, -- stripes and ears
  n = { gfx.COLOR_BROWN, gfx.COLOR_DARK_PURPLE }, -- nose
  c = { gfx.COLOR_WHITE, gfx.COLOR_LIGHT_GRAY },  -- muzzle, chest and paws
  e = { gfx.COLOR_BLUE, gfx.COLOR_BLUE },         -- eyes
  f = { gfx.COLOR_BLUE, gfx.COLOR_BLUE },         -- the flames on its tails
  k = { gfx.COLOR_WHITE, gfx.COLOR_WHITE },       -- the middle of a flame
}

local TITLE = {
  "#...# ##### #...# .###. #...# .###. ##### .###.",
  "##..# #.... #..#. #...# ##.## #...# ..#.. #...#",
  "#.#.# ####. ###.. #...# #.#.# ##### ..#.. #####",
  "#..## #.... #..#. #...# #...# #...# ..#.. #...#",
  "#...# ##### #...# .###. #...# #...# ..#.. #...#",
}
local TITLE_Z = 3     -- in front of the cube
local TITLE_Y = 11    -- where its top is on screen
local TITLE_PIXEL = 6 -- how big each # is on screen

local NUM_BOXES = 14
local BOX_SIZE = 0.12
local ORBIT = 2.3 -- how far the boxes stay from the cube's middle
local NUM_STARS = 120
local STAR_DEPTH = 6
local RASTERBAR_H = 8

function _config()
  return { name = "Nekomata Demo" }
end

function _init()
  State = { time = 0, stars = {} }
  for i = 1, NUM_STARS do
    State.stars[i] = {
      x = (math.random() - 0.5) * 8,
      y = (math.random() - 0.5) * 5,
      z = math.random() * STAR_DEPTH,
    }
  end
end

function _update(dt)
  State.time = (State.time + dt) % LOOP
end

-- An angle that makes `count` whole turns per loop.
local function turns(count)
  return State.time / LOOP * count * TAU
end

-- The rainbow moves on by `count` whole rainbows per loop.
local function rainbow(at, count)
  return RAINBOW[math.floor(at + State.time / LOOP * count * #RAINBOW) % #RAINBOW + 1]
end

-- Kept between frames, so that `_draw` makes no new tables.
local triangles = {}
local filled = 0 -- how many numbers of `triangles` this frame has used

-- Adds a triangle's corner: the middle of a box's side, then `u` times to the
-- right and `v` times down.
local function add_corner(x, y, z, right, down, u, v)
  x, y, z = x + right[1] * u + down[1] * v, y + right[2] * u + down[2] * v, z + right[3] * u + down[3] * v
  triangles[filled + 1] = CX + x * ZOOM / z -- twice as far, half as big
  triangles[filled + 2] = CY + y * ZOOM / z
  triangles[filled + 3] = z
  triangles[filled + 4], triangles[filled + 5] = 0, 0 -- no texture
  filled = filled + 5
end

-- Adds a side of a box, two triangles for each of its tiles.
local function add_side(x, y, z, right, down, light, tiles)
  local count = #tiles
  for row = 1, count do
    local v1, v2 = 2 * (row - 1) / count - 1, 2 * row / count - 1
    for column = 1, count do
      local u1, u2 = 2 * (column - 1) / count - 1, 2 * column / count - 1
      -- Between light and shade, a side is a checkerboard for a moment.
      local is_lit = light > ((row + column) % 2 == 0 and 0.28 or 0.34)
      local color = tiles[row][column][is_lit and 1 or 2]
      add_corner(x, y, z, right, down, u1, v1)
      add_corner(x, y, z, right, down, u2, v1)
      add_corner(x, y, z, right, down, u2, v2)
      triangles[filled + 1] = color
      filled = filled + 1
      add_corner(x, y, z, right, down, u1, v1)
      add_corner(x, y, z, right, down, u2, v2)
      add_corner(x, y, z, right, down, u1, v2)
      triangles[filled + 1] = color
      filled = filled + 1
    end
  end
end

-- Adds a box around x, y, z. Its three arms go from there to the middle of
-- its right, bottom and back side, so they turn the box and size it. `tiles`
-- holds rows of colors, and every side shows them.
local function add_box(x, y, z, arms, tiles)
  for i, out in ipairs(arms) do
    -- Of two opposite sides, the viewer can only see one.
    local right, down = arms[i == 1 and 3 or 1], arms[i == 2 and 3 or 2]
    local length_squared = out[1] ^ 2 + out[2] ^ 2 + out[3] ^ 2
    local facing = x * out[1] + y * out[2] + z * out[3]
    if math.abs(facing) > length_squared then
      local way = facing > 0 and -1 or 1
      local light = -way * (out[1] * LIGHT[1] + out[2] * LIGHT[2] + out[3] * LIGHT[3]) / math.sqrt(length_squared)
      add_side(x + way * out[1], y + way * out[2], z + way * out[3], right, down, light, tiles)
    end
  end
end

-- Turns one arm of a box: around the upright axis, then towards the viewer,
-- then sideways.
local function turn_arm(arm, x, y, z, spin, tilt, roll)
  local s, c = math.sin(spin), math.cos(spin)
  x, z = c * x + s * z, c * z - s * x
  s, c = math.sin(tilt), math.cos(tilt)
  y, z = c * y - s * z, s * y + c * z
  s, c = math.sin(roll), math.cos(roll)
  arm[1], arm[2], arm[3] = c * x - s * y, s * x + c * y, z
end

local function turn_arms(arms, size, spin, tilt, roll)
  turn_arm(arms[1], size, 0, 0, spin, tilt, roll)
  turn_arm(arms[2], 0, size, 0, spin, tilt, roll)
  turn_arm(arms[3], 0, 0, size, spin, tilt, roll)
end

local cube_arms = { {}, {}, {} }
local cube_tiles = {}
for row = 1, #CAT do
  cube_tiles[row] = {}
end

-- The cat stands still, and the rainbow runs outwards through its frame.
local function add_cube()
  local middle = (#CAT + 1) / 2
  for row, line in ipairs(CAT) do
    for column = 1, #line do
      local ring = math.sqrt((row - middle) ^ 2 + (column - middle) ^ 2)
      cube_tiles[row][column] = CAT_COLORS[line:sub(column, column)] or rainbow(ring, -2)
    end
  end
  local tilt = 0.45 * math.sin(turns(1)) - 0.15 -- the top shows, then the bottom
  turn_arms(cube_arms, CUBE_SIZE, turns(1), tilt, 0.25 * math.sin(turns(2)))
  add_box(0, 0.05, CUBE_Z, cube_arms, cube_tiles)
end

local orbit_arms = { {}, {}, {} }
local orbit_tiles = { {} } -- a single tile

-- A tilted ring of boxes: high behind the cube, and low in front of it.
local function add_orbit()
  for i = 1, NUM_BOXES do
    local angle = turns(1) + i / NUM_BOXES * TAU
    turn_arms(orbit_arms, BOX_SIZE, angle * 2, angle, 0)
    orbit_tiles[1][1] = RAINBOW[i % #RAINBOW + 1]
    local x, y, z = ORBIT * math.cos(angle), -0.6 * math.sin(angle + 0.7), ORBIT * math.sin(angle)
    add_box(x, y, CUBE_Z + z, orbit_arms, orbit_tiles)
  end
end

local TITLE_UNIT = TITLE_Z / ZOOM -- what is one pixel on screen, that far away
local TITLE_DEPTH = 0.07
local TITLE_ARMS = { { TITLE_PIXEL / 2 * TITLE_UNIT, 0, 0 }, { 0, TITLE_PIXEL / 2 * TITLE_UNIT, 0 }, { 0, 0, TITLE_DEPTH } }
local title_color = { gfx.COLOR_WHITE, gfx.COLOR_DARK_BLUE }
local title_tiles = { { title_color } }

-- Every pixel of the title is a box. The letters ride a wave.
local function add_title()
  for row, line in ipairs(TITLE) do
    for column = 1, #line do
      if line:sub(column, column) == "#" then
        local letter = math.floor(column / 6)
        local bob = math.floor(3 * math.sin(turns(2) - letter * 0.8) + 0.5) -- whole pixels stay sharp
        local x = (column - (#line + 1) / 2) * TITLE_PIXEL
        local y = TITLE_Y + (row - 0.5) * TITLE_PIXEL + bob - CY
        title_color[1] = rainbow(letter, -2)[1]
        add_box(x * TITLE_UNIT, y * TITLE_UNIT, TITLE_Z + TITLE_DEPTH, TITLE_ARMS, title_tiles)
      end
    end
  end
end

local function draw_stars()
  for _, star in ipairs(State.stars) do
    -- A star that has passed the viewer starts again, far away.
    local z = (star.z - State.time / LOOP * 2 * STAR_DEPTH) % STAR_DEPTH + 0.1
    local color = gfx.COLOR_DARK_BLUE
    if z < 1.5 then
      color = gfx.COLOR_WHITE
    elseif z < 3 then
      color = gfx.COLOR_LIGHT_GRAY
    elseif z < 4.5 then
      color = gfx.COLOR_INDIGO
    end
    local near, far = ZOOM / z, ZOOM / (z + 0.12) -- a near star has a longer trail
    gfx.line(CX + star.x * near, CY + star.y * near, CX + star.x * far, CY + star.y * far, color)
  end
end

local function draw_rasterbar()
  for y = 0, RASTERBAR_H - 1 do
    gfx.rect_fill(0, neko.GAME_H - RASTERBAR_H + y, neko.GAME_W, 1, rainbow(y, 6)[1])
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  draw_stars()

  filled = 0
  add_cube()
  add_orbit()
  add_title()
  -- The last frame may have had more triangles: drop what is left of them.
  for i = #triangles, filled + 1, -1 do
    triangles[i] = nil
  end
  gfx.tri_batch(triangles) -- what is nearer hides what is behind, in any order

  draw_rasterbar()
end

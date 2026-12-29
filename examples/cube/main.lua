-- A textured 3D cube, without a library. The engine only draws triangles:
-- this file turns the cube's corners, works out where each one lands on
-- screen, and hands all the sides to `gfx.tri_batch` in one call.
-- The texture is `sprites.png`, drawn once on every side.

local TEXTURE_SIZE = 32
local VIEW_DISTANCE = 4 -- from the viewer to the cube's middle
local ZOOM = 180        -- pixels per unit, at a distance of 1

-- x goes right, y goes down as on screen, and z goes away from the viewer.
local CORNERS = {
  { -1, -1, -1 }, { 1, -1, -1 }, { 1, 1, -1 }, { -1, 1, -1 },
  { -1, -1, 1 }, { 1, -1, 1 }, { 1, 1, 1 }, { -1, 1, 1 },
}

-- Each side's corners, from the texture's top-left corner clockwise.
local SIDES = {
  { 1, 2, 3, 4 }, -- front
  { 6, 5, 8, 7 }, -- back
  { 5, 1, 4, 8 }, -- left
  { 2, 6, 7, 3 }, -- right
  { 5, 6, 2, 1 }, -- top
  { 4, 3, 7, 8 }, -- bottom
}

function _config()
  return { name = "Cube" }
end

function _init()
  State = { time = 0 }
end

function _update(dt)
  State.time = State.time + dt
end

-- Turns a corner around the y axis, then tilts it around the x axis.
local function rotated(corner, turn, tilt)
  local x, y, z = corner[1], corner[2], corner[3]
  local s, c = math.sin(turn), math.cos(turn)
  x, z = c * x + s * z, c * z - s * x
  s, c = math.sin(tilt), math.cos(tilt)
  y, z = c * y - s * z, s * y + c * z
  return x, y, z
end

-- The light comes from above. `y` is the height of a side's middle, and
-- the color it returns is multiplied over the texture.
local function shade(y)
  if y < -0.3 then
    return gfx.COLOR_TRUE_WHITE
  elseif y < 0.5 then
    return gfx.COLOR_LIGHT_GRAY
  end
  return gfx.COLOR_INDIGO
end

-- Kept between frames, so that `_draw` makes no new tables.
local triangles = {}
local options = { sheet = true }
local points = {} -- where each corner lands on screen
for i = 1, #CORNERS do
  points[i] = {}
end

-- Adds one corner's five numbers after the first `n`.
local function add_corner(n, point, u, v)
  triangles[n + 1] = point.x
  triangles[n + 2] = point.y
  triangles[n + 3] = point.distance
  triangles[n + 4] = u
  triangles[n + 5] = v
  return n + 5
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  local turn = State.time * 0.9 - 2
  local tilt = 0.6 * math.sin(State.time * 0.6) -- the top shows, then the bottom
  for i, corner in ipairs(CORNERS) do
    local x, y, z = rotated(corner, turn, tilt)
    local distance = z + VIEW_DISTANCE
    -- What is twice as far away looks half as big.
    local point = points[i]
    point.x = neko.GAME_W / 2 + x * ZOOM / distance
    point.y = neko.GAME_H / 2 + y * ZOOM / distance
    point.distance = distance
    point.height = y
  end

  -- Two triangles per side. The engine hides the sides behind.
  local n = 0
  local size = TEXTURE_SIZE
  for _, side in ipairs(SIDES) do
    local a, b, c, d = points[side[1]], points[side[2]], points[side[3]], points[side[4]]
    local color = shade((a.height + c.height) / 2)

    n = add_corner(n, a, 0, 0)
    n = add_corner(n, b, size, 0)
    n = add_corner(n, c, size, size)
    triangles[n + 1] = color
    n = n + 1

    n = add_corner(n, a, 0, 0)
    n = add_corner(n, c, size, size)
    n = add_corner(n, d, 0, size)
    triangles[n + 1] = color
    n = n + 1
  end
  gfx.tri_batch(triangles, options)

  -- 2D drawing goes on top, as always.
  gfx.text("gfx.tri_batch", 4, 4, gfx.COLOR_WHITE)
end

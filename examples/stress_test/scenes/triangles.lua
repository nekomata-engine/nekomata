-- One unit of load: a small textured triangle flies through a 3D space. Lua
-- turns, moves and projects its three corners every frame, and all the
-- triangles are drawn with one gfx.tri_batch call.
--
-- Exactly, at a game resolution of 320 x 180, where x goes right, y goes down
-- and z goes away from the viewer, who is at (0, 0, 0):
--
-- Shape. The corners, around the triangle's own middle, are (0, -0.5),
--   (-0.5, 0.5) and (0.5, 0.5), all at z = 0. On the texture they are at (8, 0),
--   (0, 16) and (16, 16): the middle of the top edge and both bottom corners of
--   sprite 1, which is 16 x 16 pixels and partly transparent. No tint, no fog,
--   opaque. Seen from the front it is 16 pixels wide and high at a distance of
--   10, and 8 at 20.
-- Start. Drawn at random in this order: the middle, in steps of 0.01, with x
--   from -8 to 7.99, y from -4.5 to 4.49 and z from 10 to 19.99; its speed on
--   x, y and z, which is 0.02, 0.04 or 0.06 a frame, either way; the angle, a
--   whole number of degrees from 0 to 359; and its turn, 1, 2 or 3 degrees a
--   frame, either way.
-- Movement. Each frame the speed is added to the middle, and the turn to the
--   angle, which stays from 0 to 359. A middle that has left the box it
--   started in comes back in on the other side. All of the triangle is always
--   on the screen.
-- Corners. The triangle is turned by the angle around the y axis, and then by
--   the same angle around the x axis. So with s and c, the sine and cosine of
--   the angle, worked out once a triangle, each corner (cx, cy) does this, in
--   64-bit numbers:
--
--     back     = s * cx                            1 operation
--     x        = middle x + c * cx                 2
--     y        = middle y + c * cy + s * back      4
--     distance = middle z + s * cy - c * back      4
--     scale    = 160 / distance                    1
--     screen x = 160 + x * scale                   2
--     screen y = 90 + y * scale                    2
--
-- Table. All 16 numbers of every triangle, the ones that never change too, are
--   written each frame into one table that is kept from frame to frame, so
--   nothing is allocated.

local Rng = require("rng")
local resize = require("resize")

local CENTER_X, CENTER_Y = 160, 90 -- of the screen
local ZOOM = 160 -- pixels per unit, at a distance of 1

-- The box the middles stay in.
local LEFT, WIDTH = -8, 16
local TOP, HEIGHT = -4.5, 9
local NEAR, DEPTH = 10, 10

local STEPS = 100 -- places to start at, per unit
local SPEED = 0.02 -- per frame, times 1 to 3
local MAX_SPEED = 3

local NUMBERS = 16 -- per triangle, in the batch's table
local TINT = gfx.COLOR_TRUE_WHITE

local CORNERS = {
  { x = 0, y = -0.5, u = 8, v = 0 },
  { x = -0.5, y = 0.5, u = 0, v = 16 },
  { x = 0.5, y = 0.5, u = 16, v = 16 },
}

local TEXTURE = { sheet = true, rect = { x = 0, y = 0, w = 16, h = 16 } } -- sprite 1

local function random_speed(rng)
  local speed = Rng.int(rng, 1, MAX_SPEED)
  return Rng.int(rng, 0, 1) == 0 and -speed or speed
end

local function random_place(rng, from, size)
  return from + Rng.int(rng, 0, size * STEPS - 1) / STEPS
end

local function new_triangle(rng)
  return {
    x = random_place(rng, LEFT, WIDTH),
    y = random_place(rng, TOP, HEIGHT),
    z = random_place(rng, NEAR, DEPTH),
    vx = random_speed(rng) * SPEED,
    vy = random_speed(rng) * SPEED,
    vz = random_speed(rng) * SPEED,
    angle = Rng.int(rng, 0, 359), -- degrees
    turn = random_speed(rng), -- degrees per frame
  }
end

local function wrap(place, from, size)
  if place < from then
    return place + size
  elseif place >= from + size then
    return place - size
  end
  return place
end

local function move(triangle)
  triangle.x = wrap(triangle.x + triangle.vx, LEFT, WIDTH)
  triangle.y = wrap(triangle.y + triangle.vy, TOP, HEIGHT)
  triangle.z = wrap(triangle.z + triangle.vz, NEAR, DEPTH)
  triangle.angle = (triangle.angle + triangle.turn) % 360
end

-- Writes the triangle's 16 numbers into `batch`, after the first `n`.
local function project(triangle, batch, n)
  local middle_x, middle_y, middle_z = triangle.x, triangle.y, triangle.z
  local angle = math.rad(triangle.angle)
  local s, c = math.sin(angle), math.cos(angle)
  for i = 1, #CORNERS do
    local corner = CORNERS[i]
    local cx, cy = corner.x, corner.y
    local back = s * cx
    local x = middle_x + c * cx
    local y = middle_y + c * cy + s * back
    local distance = middle_z + s * cy - c * back
    local scale = ZOOM / distance
    batch[n + 1] = CENTER_X + x * scale
    batch[n + 2] = CENTER_Y + y * scale
    batch[n + 3] = distance
    batch[n + 4] = corner.u
    batch[n + 5] = corner.v
    n = n + 5
  end
  batch[n + 1] = TINT
end

local Triangles = {
  name = "Triangles",
  unit = "triangles",
  start_load = 200,
}

function Triangles.enter(data)
  data.triangles = {}
  data.batch = {} -- what gfx.tri_batch is given
end

function Triangles.set_load(data, load)
  resize(data.triangles, load, function()
    return new_triangle(data.rng)
  end)
  -- The next update writes the numbers of the triangles added.
  local batch = data.batch
  for i = #batch, load * NUMBERS + 1, -1 do
    batch[i] = nil
  end
end

function Triangles.update(data)
  local triangles, batch = data.triangles, data.batch
  for i = 1, #triangles do
    local triangle = triangles[i]
    move(triangle)
    project(triangle, batch, (i - 1) * NUMBERS)
  end
end

function Triangles.draw(data)
  gfx.tri_batch(data.batch, TEXTURE)
end

return Triangles

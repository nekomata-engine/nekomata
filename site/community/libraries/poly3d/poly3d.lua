-- poly3d.lua: simple 3D, like that of the first 3D consoles. Lua moves the
-- points, and the engine draws the triangles with `gfx.tri_batch`.
--
-- The axes: x goes right, y goes UP, and z goes away from the viewer.
--
-- 1. Make a mesh: the points and faces of one object, as plain data. A box is
--    ready-made.
--
--      Poly3D = require("poly3d")
--
--      local CRATE = Poly3D.box(2, 2, 2, gfx.COLOR_ORANGE, gfx.COLOR_BROWN, gfx.COLOR_PEACH)
--      local KITE = {
--        points = { { -1, 0, 0 }, { 0, 1, 0 }, { 1, 0, 0 }, { 0, -2, 0 } },
--        faces = { { 1, 2, 3, 4, color = gfx.COLOR_RED } },
--        both_sides = true,
--      }
--
--    A face has three or four corners, each the number of a point, clockwise
--    as seen from outside. From behind it isn't drawn, unless the mesh says
--    `both_sides = true`.
--
-- 2. Keep a 3D camera, a table with a position and a direction. It's plain data
--    too, so both can live in State and survive live reload.
--
--      State = { eye = { x = 0, y = 2, z = -10 }, crate = { x = 0, y = 1, z = 5, yaw = 0 } }
--
-- 3. Draw between `begin` and `finish`. A mesh can be drawn at many places. A
--    place is any table with some of these fields, so an object of your game
--    can be one: `x, y, z`, `pitch, yaw, roll` in radians, and `scale`.
--
--      local FOG = { color = gfx.COLOR_BLUE, from = 20, to = 60 } -- optional
--      local KITE_PLACE = { x = 3, y = 4, z = 8 }
--
--      function _draw()
--        gfx.clear(gfx.COLOR_BLUE)
--        Poly3D.begin(State.eye, FOG)
--        Poly3D.draw(CRATE, State.crate)
--        Poly3D.draw(KITE, KITE_PLACE)
--        local triangles = Poly3D.finish()
--        gfx.text(triangles .. " triangles", 4, 4, gfx.COLOR_WHITE)
--      end
--
--    To draw something 2D over a point of the scene, ask `to_screen` where it is.
--
-- Good to know:
-- - Whatever is nearer than 1 is cut away, so choose a unit that keeps your
--   scene farther than that.
-- - Positive `pitch` lifts the nose, `yaw` turns it to the right, and `roll`
--   drops the right wing. Roll comes first, then pitch, then yaw.
-- - Drawing makes no new tables, so keep your places and your fog in tables too,
--   as above, instead of writing them out in `_draw`.
-- - The matrices work without the rest. For a part that hangs on another, such as
--   a turret on a tank, combine two and draw the mesh there: `draw` also takes
--   a matrix as the place.
--
--      local turret = Poly3D.combine(Poly3D.turn(0, State.aim, 0), Poly3D.place(State.tank))

local Poly3D = {}

-- The engine cuts away what is nearer than this.
local NEAR = 1

---@alias Poly3D.Matrix number[] 12 numbers, three rows of four: what x, y and z become

---@class Poly3D.Place where an object is, and how it's turned. Everything can be left out.
---@field x? number
---@field y? number
---@field z? number
---@field pitch? number in radians, like the next two
---@field yaw? number
---@field roll? number
---@field scale? number 1 when left out

---@class Poly3D.Camera the 3D camera: where the scene is seen from. Everything can be left out.
---@field x? number
---@field y? number
---@field z? number
---@field pitch? number in radians, like the next two
---@field yaw? number
---@field roll? number
---@field zoom? number how many pixels wide one unit is at a distance of 1. Half the screen's width when left out

---@class Poly3D.Mesh
---@field points number[][] each `{ x, y, z }`
---@field faces Poly3D.Face[]
---@field both_sides? boolean draws the faces from behind too

---@class Poly3D.Face three or four numbers of points, clockwise as seen from outside
---@field [integer] integer
---@field color integer a gfx.COLOR_* constant

---@class Poly3D.Fog
---@field color integer the color that far things fade into
---@field from number the distance where that starts
---@field to number the distance where only the color is left

------------------------------------------------------------------ matrices
-- Each function here takes a table as its last argument, to put its matrix into.
-- Without it, it makes a new one.

local function fill(into, a, b, c, d, e, f, g, h, i, j, k, l)
  into = into or {}
  into[1], into[2], into[3], into[4] = a, b, c, d
  into[5], into[6], into[7], into[8] = e, f, g, h
  into[9], into[10], into[11], into[12] = i, j, k, l
  return into
end

-- Moves by x, y, z.
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.move(x, y, z, into)
  return fill(into, 1, 0, 0, x, 0, 1, 0, y, 0, 0, 1, z)
end

-- Makes x, y and z that many times larger. With one number, all three.
---@param x number
---@param y? number
---@param z? number
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.scale(x, y, z, into)
  return fill(into, x, 0, 0, 0, 0, y or x, 0, 0, 0, 0, z or x, 0)
end

-- Turns around the middle, by three angles in radians.
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.turn(pitch, yaw, roll, into)
  local sp, cp = math.sin(pitch), math.cos(pitch)
  local sy, cy = math.sin(yaw), math.cos(yaw)
  local sr, cr = math.sin(roll), math.cos(roll)
  return fill(into,
    cr * cy + sr * sp * sy, sr * cy - cr * sp * sy, cp * sy, 0,
    -sr * cp, cr * cp, sp, 0,
    sr * sp * cy - cr * sy, -sr * sy - cr * sp * cy, cp * cy, 0)
end

-- Turns a point in front of the viewer into `x * distance, y * distance,
-- distance`, with x, y its place on screen: divide the first two by the third.
-- `zoom` is as in Poly3D.Camera, and `middle_x, middle_y` is the screen's middle.
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.perspective(zoom, middle_x, middle_y, into)
  return fill(into, zoom, 0, middle_x, 0, 0, -zoom, middle_y, 0, 0, 0, 1, 0)
end

-- One matrix that does what `first` does, and then what `second` does.
---@param first Poly3D.Matrix
---@param second Poly3D.Matrix
---@param into? Poly3D.Matrix may be one of the two
---@return Poly3D.Matrix
function Poly3D.combine(first, second, into)
  local a, b, c, d = first[1], first[2], first[3], first[4]
  local e, f, g, h = first[5], first[6], first[7], first[8]
  local i, j, k, l = first[9], first[10], first[11], first[12]
  local x1, y1, z1, w1 = second[1], second[2], second[3], second[4]
  local x2, y2, z2, w2 = second[5], second[6], second[7], second[8]
  local x3, y3, z3, w3 = second[9], second[10], second[11], second[12]
  return fill(into,
    x1 * a + y1 * e + z1 * i, x1 * b + y1 * f + z1 * j, x1 * c + y1 * g + z1 * k, x1 * d + y1 * h + z1 * l + w1,
    x2 * a + y2 * e + z2 * i, x2 * b + y2 * f + z2 * j, x2 * c + y2 * g + z2 * k, x2 * d + y2 * h + z2 * l + w2,
    x3 * a + y3 * e + z3 * i, x3 * b + y3 * f + z3 * j, x3 * c + y3 * g + z3 * k, x3 * d + y3 * h + z3 * l + w3)
end

-- Where a matrix takes the point x, y, z.
---@param matrix Poly3D.Matrix
---@return number x
---@return number y
---@return number z
function Poly3D.apply(matrix, x, y, z)
  return matrix[1] * x + matrix[2] * y + matrix[3] * z + matrix[4],
    matrix[5] * x + matrix[6] * y + matrix[7] * z + matrix[8],
    matrix[9] * x + matrix[10] * y + matrix[11] * z + matrix[12]
end

-- The matrix of a place: it scales, turns, then moves.
---@param place Poly3D.Place
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.place(place, into)
  local m = Poly3D.turn(place.pitch or 0, place.yaw or 0, place.roll or 0, into)
  local scale = place.scale or 1
  m[1], m[2], m[3], m[4] = m[1] * scale, m[2] * scale, m[3] * scale, place.x or 0
  m[5], m[6], m[7], m[8] = m[5] * scale, m[6] * scale, m[7] * scale, place.y or 0
  m[9], m[10], m[11], m[12] = m[9] * scale, m[10] * scale, m[11] * scale, place.z or 0
  return m
end

------------------------------------------------------------------- drawing

-- Work tables, kept from frame to frame so that drawing makes no garbage.
local view, turned, lens, whole = {}, {}, {}, {}
-- Each point of the mesh being drawn: its distance, and its place on screen.
-- One nearer than NEAR has that place still multiplied by its distance.
local xs, ys, distances = {}, {}, {}
-- The corners that are left of a face once it's cut.
local cut_x, cut_y, cut_d = {}, {}, {}

-- What this frame has collected: the flat table for `gfx.tri_batch`, and how
-- many of its numbers are in use.
local triangles, used = {}, 0
local options = {}
local is_drawing = false

-- The part of the scene that shows, in game-space pixels.
local left, top, right, bottom = 0, 0, 0, 0

-- The meshes that were found to be in order, so that each is looked at once.
local checked = setmetatable({}, { __mode = "k" })

-- An error at the line in the game that called the library.
local function check(passed, message)
  if not passed then error("poly3d: " .. message, 3) end
end

-- What is wrong with a mesh, or nil.
local function problem_with(mesh)
  if type(mesh) ~= "table" or type(mesh.points) ~= "table" or type(mesh.faces) ~= "table" then
    return "a mesh needs points and faces"
  end
  for i, point in ipairs(mesh.points) do
    for axis = 1, 3 do
      if type(point[axis]) ~= "number" then return ("point %d needs three numbers"):format(i) end
    end
  end
  for i, face in ipairs(mesh.faces) do
    if #face ~= 3 and #face ~= 4 then return ("face %d needs three or four corners"):format(i) end
    for _, corner in ipairs(face) do
      if not mesh.points[corner] then return ("face %d has no point %s"):format(i, tostring(corner)) end
    end
    if type(face.color) ~= "number" then return ("face %d needs a color"):format(i) end
  end
end

-- The matrix that takes a point of the scene to its place on screen.
local function view_from(camera, into)
  local m = Poly3D.turn(camera.pitch or 0, camera.yaw or 0, camera.roll or 0, turned)
  local x, y, z = camera.x or 0, camera.y or 0, camera.z or 0
  -- The turn the other way around: its rows become columns.
  fill(m,
    m[1], m[5], m[9], -(m[1] * x + m[5] * y + m[9] * z),
    m[2], m[6], m[10], -(m[2] * x + m[6] * y + m[10] * z),
    m[3], m[7], m[11], -(m[3] * x + m[7] * y + m[11] * z))
  Poly3D.perspective(camera.zoom or neko.GAME_W / 2, neko.GAME_W / 2, neko.GAME_H / 2, lens)
  return Poly3D.combine(m, lens, into)
end

-- Starts a frame's scene, seen from `camera`. If you move the whole picture
-- with `gfx.camera`, do that first.
---@param camera Poly3D.Camera
---@param fog? Poly3D.Fog
function Poly3D.begin(camera, fog)
  check(type(camera) == "table", "begin needs a 3D camera, a table with x, y and z")
  view_from(camera, view)
  left, top = gfx.camera()
  gfx.camera(left, top) -- asking for it had put it back to 0, 0
  right, bottom = left + neko.GAME_W, top + neko.GAME_H
  options.fog = fog
  used, is_drawing = 0, true
end

-- Adds one triangle to the batch.
local function add(ax, ay, ad, bx, by, bd, cx, cy, cd, color)
  local t, n = triangles, used
  t[n + 1], t[n + 2], t[n + 3], t[n + 4], t[n + 5] = ax, ay, ad, 0, 0
  t[n + 6], t[n + 7], t[n + 8], t[n + 9], t[n + 10] = bx, by, bd, 0, 0
  t[n + 11], t[n + 12], t[n + 13], t[n + 14], t[n + 15] = cx, cy, cd, 0, 0
  t[n + 16] = color
  used = n + 16
end

-- Draws a face that reaches behind NEAR: cuts that part off, and fills what is
-- left, which has up to five corners.
local function add_cut(face, color, both_sides)
  local n = 0
  local from = face[#face]
  local fx, fy, fd = xs[from], ys[from], distances[from]
  if fd >= NEAR then fx, fy = fx * fd, fy * fd end
  for i = 1, #face do
    local to = face[i]
    local tx, ty, td = xs[to], ys[to], distances[to]
    if td >= NEAR then tx, ty = tx * td, ty * td end
    if (fd >= NEAR) ~= (td >= NEAR) then
      local along = (NEAR - fd) / (td - fd)
      n = n + 1
      cut_x[n], cut_y[n] = (fx + (tx - fx) * along) / NEAR, (fy + (ty - fy) * along) / NEAR
      cut_d[n] = NEAR
    end
    if td >= NEAR then
      n = n + 1
      cut_x[n], cut_y[n], cut_d[n] = tx / td, ty / td, td
    end
    fx, fy, fd = tx, ty, td
  end
  if n < 3 then return end

  local x1, y1, d1 = cut_x[1], cut_y[1], cut_d[1]
  local area = 0 -- above 0 when the corners go around clockwise on screen
  local low_x, high_x, low_y, high_y = x1, x1, y1, y1
  for i = 2, n do
    local x, y = cut_x[i], cut_y[i]
    low_x, high_x = math.min(low_x, x), math.max(high_x, x)
    low_y, high_y = math.min(low_y, y), math.max(high_y, y)
    if i < n then area = area + (x - x1) * (cut_y[i + 1] - y1) - (y - y1) * (cut_x[i + 1] - x1) end
  end
  if area <= 0 and not both_sides then return end
  if high_x < left or low_x > right or high_y < top or low_y > bottom then return end
  for i = 2, n - 1 do
    add(x1, y1, d1, cut_x[i], cut_y[i], cut_d[i], cut_x[i + 1], cut_y[i + 1], cut_d[i + 1], color)
  end
end

-- Draws `mesh` at a place: a table with `x, y, z` and so on, or a matrix.
-- `color` replaces the colors of all its faces, for a flash or a shadow.
---@param mesh Poly3D.Mesh
---@param place Poly3D.Place|Poly3D.Matrix
---@param color? integer a gfx.COLOR_* constant
function Poly3D.draw(mesh, place, color)
  check(is_drawing, "call begin before draw")
  check(type(place) == "table", "draw needs a place, a table with x, y and z")
  if not checked[mesh] then
    local problem = problem_with(mesh)
    check(not problem, problem)
    checked[mesh] = true
  end

  -- Every point once, though several faces share it.
  local m = Poly3D.combine(place[1] and place or Poly3D.place(place, whole), view, whole)
  local m1, m2, m3, m4 = m[1], m[2], m[3], m[4]
  local m5, m6, m7, m8 = m[5], m[6], m[7], m[8]
  local m9, m10, m11, m12 = m[9], m[10], m[11], m[12]
  local xs, ys, distances = xs, ys, distances
  local points = mesh.points
  local is_in_front = false
  for i = 1, #points do
    local point = points[i]
    local x, y, z = point[1], point[2], point[3]
    local d = m9 * x + m10 * y + m11 * z + m12
    distances[i] = d
    if d >= NEAR then
      xs[i], ys[i] = (m1 * x + m2 * y + m3 * z + m4) / d, (m5 * x + m6 * y + m7 * z + m8) / d
      is_in_front = true
    else
      xs[i], ys[i] = m1 * x + m2 * y + m3 * z + m4, m5 * x + m6 * y + m7 * z + m8
    end
  end
  if not is_in_front then return end

  local left, top, right, bottom = left, top, right, bottom
  local faces, both_sides = mesh.faces, mesh.both_sides
  for i = 1, #faces do
    local face = faces[i]
    local a, b, c, d = face[1], face[2], face[3], face[4]
    local e = d or c -- the last corner
    local ad, bd, cd, ed = distances[a], distances[b], distances[c], distances[e]
    if ad >= NEAR and bd >= NEAR and cd >= NEAR and ed >= NEAR then
      local ax, ay, bx, by, cx, cy, ex, ey = xs[a], ys[a], xs[b], ys[b], xs[c], ys[c], xs[e], ys[e]
      -- Above 0 when the corners go around clockwise on screen.
      local area = (cx - ax) * (ey - by) - (cy - ay) * (ex - bx)
      if (area > 0 or both_sides)
        and (ax >= left or bx >= left or cx >= left or ex >= left)
        and (ax <= right or bx <= right or cx <= right or ex <= right)
        and (ay >= top or by >= top or cy >= top or ey >= top)
        and (ay <= bottom or by <= bottom or cy <= bottom or ey <= bottom) then
        add(ax, ay, ad, bx, by, bd, cx, cy, cd, color or face.color)
        if d then add(ax, ay, ad, cx, cy, cd, ex, ey, ed, color or face.color) end
      end
    elseif ad >= NEAR or bd >= NEAR or cd >= NEAR or ed >= NEAR then
      add_cut(face, color or face.color, both_sides)
    end
  end
end

-- Draws everything since `begin`, and returns the number of triangles.
---@return integer
function Poly3D.finish()
  check(is_drawing, "call begin before finish")
  is_drawing = false
  -- The engine draws the whole table, so what an earlier frame left has to go.
  for i = #triangles, used + 1, -1 do triangles[i] = nil end
  -- Looked up here each time: the engine gives `_draw` its own drawing functions.
  if used > 0 then gfx.tri_batch(triangles, options) end
  return math.floor(used / 16)
end

-- Where the point x, y, z of the scene is on screen, and its distance. Returns
-- nil when it's nearer than 1 or behind the viewer. It works in `_update` too.
---@param camera Poly3D.Camera
---@return number? x
---@return number? y
---@return number? distance
function Poly3D.to_screen(camera, x, y, z)
  local across, down, distance = Poly3D.apply(view_from(camera, whole), x, y, z)
  if distance < NEAR then return nil end
  return across / distance, down / distance, distance
end

------------------------------------------------------------- ready-made meshes

-- A box around the middle, `width` along x, `height` along y and `depth` along
-- z. `front` colors its front and back, `side` its left and right, and `top` its
-- top and bottom. Without the last two, it's all one color. Its faces are in
-- the order front, back, left, right, top, bottom.
---@param width number
---@param height number
---@param depth number
---@param front integer a gfx.COLOR_* constant
---@param side? integer
---@param top? integer
---@return Poly3D.Mesh
function Poly3D.box(width, height, depth, front, side, top)
  local x, y, z = width / 2, height / 2, depth / 2
  side, top = side or front, top or front
  return {
    points = {
      { -x, y, -z }, { x, y, -z }, { x, -y, -z }, { -x, -y, -z },
      { -x, y, z }, { x, y, z }, { x, -y, z }, { -x, -y, z },
    },
    faces = {
      { 1, 2, 3, 4, color = front }, { 6, 5, 8, 7, color = front },
      { 5, 1, 4, 8, color = side }, { 2, 6, 7, 3, color = side },
      { 5, 6, 2, 1, color = top }, { 4, 3, 7, 8, color = top },
    },
  }
end

return Poly3D

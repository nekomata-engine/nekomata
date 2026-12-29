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
-- 4. Pictures: a sprite by its number, or an image by its name. A floor lies flat
--    and a wall stands. Both show their picture once, or repeat it, and are meshes
--    like any other. A billboard stands at a place and always faces you, for a
--    tree or a kart.
--
--      Poly3D.set_sheet_columns(8) -- how many sprites a row of sprites.png has
--
--      local TRACK = Poly3D.floor(200, 200, "track") -- images/track.png, once
--      local GRASS = Poly3D.floor(900, 900, 3, 4)    -- sprite 3, on tiles of 4 by 4
--      local HEDGE = Poly3D.wall(40, 4, "hedge", 8)  -- on tiles of 8 by 8
--      local CHEST = Poly3D.box(3, 2, 2, { picture = "chest" }, gfx.COLOR_BROWN)
--      local GRASS_PLACE = { y = -0.5 }
--
--      -- in _draw, between begin and finish
--      Poly3D.draw(GRASS, GRASS_PLACE)
--      Poly3D.draw(TRACK, State.track)
--      Poly3D.billboard("tree", State.tree, 6) -- 6 units high, standing on its place
--      Poly3D.billboard(5, State.kart, 2)
--
-- 5. Your own meshes take pictures too, a different one on each face if you like.
--    With four corners, start at the picture's top left, and it shows once:
--
--      { 1, 2, 3, 4, picture = "door" }
--
--    To show a part of it, or repeat it, say where each corner is in the picture,
--    with two numbers for each: 0, 0 is its top left and 1, 1 its bottom right,
--    whatever its size. Past those it starts again. A `color` is its tint.
--
--      local HOUSE = {
--        points = {
--          { -4, 3, 0 }, { 4, 3, 0 }, { 4, 0, 0 }, { -4, 0, 0 }, -- the front
--          { 0, 6, 0 },                                          -- the top of the gable
--        },
--        faces = {
--          { 1, 2, 3, 4, picture = "bricks", uv = { 0, 0, 2, 0, 2, 1, 0, 1 } }, -- twice, side by side
--          { 1, 5, 2, picture = "planks", uv = { 0, 1, 0.5, 0, 1, 1 }, color = gfx.COLOR_PEACH },
--        },
--      }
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
-- - A billboard's place is the middle of its picture's bottom. It isn't turned:
--   the picture is always flat to the screen, so looking down from above doesn't
--   make it shorter. When the 3D camera rolls, it leans with the scene. All of
--   it is at one distance, and it goes away as a whole when that is below 1.
-- - Everything with one picture goes to the engine in one batch. The billboards of
--   all sprites share one too, but each sprite on a face has its own, because
--   only then can it repeat. A few more batches cost next to nothing.
-- - See-through pixels of a picture show what is behind them, so a wall can be a
--   fence. Say `both_sides = true` on its mesh to see it from behind too.
-- - A viewer who walks has to keep about 1.6 away from walls, or the cut at 1
--   opens a hole in them. More if the zoom is lower.
-- - Two floors at one height flicker where they overlap, so put one a bit lower.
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

---@alias Poly3D.Picture integer|string what a texture comes from: a sprite of sprites.png, or the name of an image

---@class Poly3D.Face three or four numbers of points, clockwise as seen from outside
---@field [integer] integer
---@field color? integer a gfx.COLOR_* constant. With a picture, it's the tint and can be left out
---@field picture? Poly3D.Picture its texture
---@field uv? number[] where each corner is in the picture, `{ u1, v1, u2, v2, ... }`. 0, 0 is its top left and 1, 1 its bottom right. Past those, it repeats. Four corners can do without: they show the whole picture, from its top left

---@class Poly3D.Surface what the side of a box shows: a picture
---@field picture Poly3D.Picture
---@field color? integer its tint, a gfx.COLOR_* constant
---@field uv? number[] as in Poly3D.Face. The whole picture when left out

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
local cut_x, cut_y, cut_d, cut_u, cut_v = {}, {}, {}, {}, {}

-- One batch for each picture that was ever drawn, by its sprite index or image
-- name. Two more: one for the faces without a picture, and one for the whole
-- sheet, which holds the billboards of all its sprites. A batch has the flat
-- table for `gfx.tri_batch`, its options, how many of the table's numbers are in
-- use, and how many pixels a u and a v of 1 are.
local batches = {}
local FLAT, SHEET = false, true
-- The batches that this frame uses, in the order they came up.
local frame_batches, batch_count = {}, 0
local frame = 0
local is_drawing = false

-- The batch being filled, and what it's for. The rest is its own fields, kept
-- here while it's filled, because that is faster.
local batch, chosen
local triangles, used, u_size, v_size = {}, 0, 0, 0

local fog
local sheet_columns -- set by the game
-- For the billboards: the 3D camera's zoom, and which way their right side goes
-- on screen, as x and y of length 1.
local zoom, right_x, right_y = 1, 1, 0

-- The part of the scene that shows, in game-space pixels.
local left, top, right, bottom = 0, 0, 0, 0

-- The meshes that were found to be in order, so that each is looked at once.
local checked = setmetatable({}, { __mode = "k" })

-- An error at the line in the game that called the library.
local function check(passed, message)
  if not passed then error("poly3d: " .. message, 3) end
end

-- What is wrong with a picture, or nil.
local function problem_with_picture(picture)
  if type(picture) == "string" then return nil end
  if type(picture) ~= "number" then return "a picture is a sprite's number or an image's name" end
  if not sheet_columns then
    return "to draw a sprite, first call Poly3D.set_sheet_columns with how many sprites a row of sprites.png has"
  end
end

-- Whether a face's `uv` has two numbers for each corner.
local function fits(uv, corners)
  if uv == nil then return corners == 4 end
  if type(uv) ~= "table" or #uv ~= corners * 2 then return false end
  for _, value in ipairs(uv) do
    if type(value) ~= "number" then return false end
  end
  return true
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
    if face.picture == nil then
      if type(face.color) ~= "number" then return ("face %d needs a color or a picture"):format(i) end
    else
      local problem = problem_with_picture(face.picture)
      if problem then return ("face %d: %s"):format(i, problem) end
      if not fits(face.uv, #face) then
        return ("face %d needs a uv with two numbers for each corner"):format(i)
      end
    end
  end
end

-- Tells how many sprites a row of sprites.png has: its width divided by
-- `sprite_size`. A game that draws sprites calls it once, outside its functions.
---@param columns integer
function Poly3D.set_sheet_columns(columns)
  sheet_columns = columns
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
---@param scene_fog? Poly3D.Fog
function Poly3D.begin(camera, scene_fog)
  check(type(camera) == "table", "begin needs a 3D camera, a table with x, y and z")
  view_from(camera, view)
  left, top = gfx.camera()
  gfx.camera(left, top) -- asking for it had put it back to 0, 0
  right, bottom = left + neko.GAME_W, top + neko.GAME_H
  -- A billboard leans with the scene, and hangs upside down if the scene does.
  local roll, way_up = camera.roll or 0, math.cos(camera.pitch or 0) < 0 and -1 or 1
  zoom, right_x, right_y = camera.zoom or neko.GAME_W / 2, math.cos(roll) * way_up, -math.sin(roll) * way_up
  fog = scene_fog
  frame, batch_count = frame + 1, 0
  batch, chosen = nil, nil
  is_drawing = true
end

-- Where a sprite is in sprites.png, in pixels.
local function cell_of(index)
  local size = neko.SPRITE_SIZE
  local column = (index - 1) % sheet_columns
  return column * size, (index - 1 - column) / sheet_columns * size, size
end

-- How large a picture is, in pixels.
local function size_of(picture)
  if type(picture) == "number" then return neko.SPRITE_SIZE, neko.SPRITE_SIZE end
  local width, height
  if type(picture) == "string" then width, height = gfx.img_size(picture) end
  return width or 1, height or 1 -- a missing image isn't drawn anyway
end

local function new_batch(picture)
  local options = {}
  if type(picture) == "string" then
    options.image = picture
  elseif picture == SHEET then
    options.sheet = true
  elseif picture ~= FLAT then
    -- Only a batch with a rect can repeat one cell of the sheet.
    local x, y, size = cell_of(picture)
    options.sheet, options.rect = true, { x = x, y = y, w = size, h = size }
  end
  return { triangles = {}, options = options }
end

-- Makes `add` put its triangles into the batch of this picture.
local function choose(picture)
  if batch then batch.used = used end
  batch, chosen = batches[picture], picture
  if not batch then
    batch = new_batch(picture)
    batches[picture] = batch
  end
  if batch.frame ~= frame then
    batch.frame, batch.used, batch.options.fog = frame, 0, fog
    batch_count = batch_count + 1
    frame_batches[batch_count] = batch
    -- Asked again in each frame, because live reload can bring another image.
    batch.u_size, batch.v_size = size_of(picture)
  end
  triangles, used, u_size, v_size = batch.triangles, batch.used, batch.u_size, batch.v_size
end

-- Adds one triangle to the chosen batch.
local function add(ax, ay, ad, au, av, bx, by, bd, bu, bv, cx, cy, cd, cu, cv, color)
  local t, n = triangles, used
  t[n + 1], t[n + 2], t[n + 3], t[n + 4], t[n + 5] = ax, ay, ad, au, av
  t[n + 6], t[n + 7], t[n + 8], t[n + 9], t[n + 10] = bx, by, bd, bu, bv
  t[n + 11], t[n + 12], t[n + 13], t[n + 14], t[n + 15] = cx, cy, cd, cu, cv
  t[n + 16] = color
  used = n + 16
end

-- The uv of a face that has none: the whole picture. A face without a picture
-- gets it too, because the batch needs the numbers, but doesn't use them.
local WHOLE_PICTURE = { 0, 0, 1, 0, 1, 1, 0, 1 }
local NO_TINT = gfx.COLOR_TRUE_WHITE

-- Draws a face that reaches behind NEAR: cuts that part off, and fills what is
-- left, which has up to five corners.
local function add_cut(face, color, both_sides)
  local n = 0
  local corners, uv = #face, face.uv or WHOLE_PICTURE
  local from = face[corners]
  local fx, fy, fd = xs[from], ys[from], distances[from]
  local fu, fv = uv[corners * 2 - 1], uv[corners * 2]
  if fd >= NEAR then fx, fy = fx * fd, fy * fd end
  for i = 1, corners do
    local to = face[i]
    local tx, ty, td = xs[to], ys[to], distances[to]
    local tu, tv = uv[i * 2 - 1], uv[i * 2]
    if td >= NEAR then tx, ty = tx * td, ty * td end
    if (fd >= NEAR) ~= (td >= NEAR) then
      local along = (NEAR - fd) / (td - fd)
      n = n + 1
      cut_x[n], cut_y[n] = (fx + (tx - fx) * along) / NEAR, (fy + (ty - fy) * along) / NEAR
      cut_d[n] = NEAR
      cut_u[n], cut_v[n] = fu + (tu - fu) * along, fv + (tv - fv) * along
    end
    if td >= NEAR then
      n = n + 1
      cut_x[n], cut_y[n], cut_d[n], cut_u[n], cut_v[n] = tx / td, ty / td, td, tu, tv
    end
    fx, fy, fd, fu, fv = tx, ty, td, tu, tv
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

  local picture = face.picture or FLAT
  if picture ~= chosen then choose(picture) end
  for i = 1, n do cut_u[i], cut_v[i] = cut_u[i] * u_size, cut_v[i] * v_size end
  for i = 2, n - 1 do
    add(x1, y1, d1, cut_u[1], cut_v[1],
      cut_x[i], cut_y[i], cut_d[i], cut_u[i], cut_v[i],
      cut_x[i + 1], cut_y[i + 1], cut_d[i + 1], cut_u[i + 1], cut_v[i + 1], color)
  end
end

-- Draws `mesh` at a place: a table with `x, y, z` and so on, or a matrix.
-- `color` replaces the colors of all its faces, for a flash or a shadow. On a
-- picture it's the tint.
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
        local picture = face.picture or FLAT
        if picture ~= chosen then choose(picture) end
        local tint = color or face.color or NO_TINT
        local uv = face.uv or WHOLE_PICTURE
        local wide, high = u_size, v_size
        local au, av, cu, cv = uv[1] * wide, uv[2] * high, uv[5] * wide, uv[6] * high
        add(ax, ay, ad, au, av, bx, by, bd, uv[3] * wide, uv[4] * high, cx, cy, cd, cu, cv, tint)
        if d then add(ax, ay, ad, au, av, cx, cy, cd, cu, cv, ex, ey, ed, uv[7] * wide, uv[8] * high, tint) end
      end
    elseif ad >= NEAR or bd >= NEAR or cd >= NEAR or ed >= NEAR then
      add_cut(face, color or face.color or NO_TINT, both_sides)
    end
  end
end

-- Stands a picture at a place, always facing the viewer: a sprite's number, or
-- an image's name. The middle of its bottom is at the place's `x, y, z`. It is
-- `height` high, times the place's `scale`, and as wide as the picture asks for.
-- `color` is its tint, and `is_mirrored` swaps its left and right.
---@param picture Poly3D.Picture
---@param place Poly3D.Place it isn't turned: a billboard has no pitch, yaw or roll
---@param height number
---@param color? integer a gfx.COLOR_* constant
---@param is_mirrored? boolean
function Poly3D.billboard(picture, place, height, color, is_mirrored)
  check(is_drawing, "call begin before billboard")
  local problem = problem_with_picture(picture)
  check(not problem, problem)
  check(type(place) == "table" and not place[1], "billboard needs a place, a table with x, y and z")
  check(type(height) == "number", "billboard needs a height")

  local foot_x, foot_y, d = Poly3D.apply(view, place.x or 0, place.y or 0, place.z or 0)
  if d < NEAR then return end
  foot_x, foot_y = foot_x / d, foot_y / d
  local u, v, width_px, height_px = 0, 0, size_of(picture)
  local high = height * (place.scale or 1) * zoom / d
  local wide = high * width_px / height_px
  local reach = high + wide
  if foot_x + reach < left or foot_x - reach > right or foot_y + reach < top or foot_y - reach > bottom then return end

  -- The sprites of one sheet share a batch, each with its own part of the sheet.
  if type(picture) == "number" then
    u, v = cell_of(picture)
    if chosen ~= SHEET then choose(SHEET) end
  elseif chosen ~= picture then
    choose(picture)
  end
  local left_u, right_u = u, u + width_px
  if is_mirrored then left_u, right_u = right_u, left_u end
  -- From the foot to its right corner, and from there to the top.
  local side_x, side_y = right_x * wide / 2, right_y * wide / 2
  local up_x, up_y = right_y * high, -right_x * high
  local ax, ay, bx, by = foot_x - side_x + up_x, foot_y - side_y + up_y, foot_x + side_x + up_x, foot_y + side_y + up_y
  local cx, cy, ex, ey = foot_x + side_x, foot_y + side_y, foot_x - side_x, foot_y - side_y
  local low_v = v + height_px
  add(ax, ay, d, left_u, v, bx, by, d, right_u, v, cx, cy, d, right_u, low_v, color or NO_TINT)
  add(ax, ay, d, left_u, v, cx, cy, d, right_u, low_v, ex, ey, d, left_u, low_v, color or NO_TINT)
end

-- Draws everything since `begin`, and returns the number of triangles.
---@return integer
function Poly3D.finish()
  check(is_drawing, "call begin before finish")
  is_drawing = false
  if batch then batch.used = used end
  local count = 0
  for i = 1, batch_count do
    local done = frame_batches[i]
    local values = done.triangles
    -- The engine draws the whole table, so what an earlier frame left has to go.
    for n = #values, done.used + 1, -1 do values[n] = nil end
    -- Looked up here each time: the engine gives `_draw` its own drawing functions.
    gfx.tri_batch(values, done.options)
    count = count + done.used / 16
  end
  return math.floor(count)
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

local function box_face(a, b, c, d, surface)
  if type(surface) ~= "table" then return { a, b, c, d, color = surface } end
  return { a, b, c, d, picture = surface.picture, color = surface.color, uv = surface.uv }
end

-- A box around the middle, `width` along x, `height` along y and `depth` along
-- z. `front` colors its front and back, `side` its left and right, and `top` its
-- top and bottom. Without the last two, it's all like the front. Each is a color,
-- or a table with a picture: `{ picture = "crate" }`. Its faces are in the
-- order front, back, left, right, top, bottom.
---@param width number
---@param height number
---@param depth number
---@param front integer|Poly3D.Surface a gfx.COLOR_* constant, or a picture
---@param side? integer|Poly3D.Surface
---@param top? integer|Poly3D.Surface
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
      box_face(1, 2, 3, 4, front), box_face(6, 5, 8, 7, front),
      box_face(5, 1, 4, 8, side), box_face(2, 6, 7, 3, side),
      box_face(5, 6, 2, 1, top), box_face(4, 3, 7, 8, top),
    },
  }
end

-- The uv of a rectangle that shows a picture once, or repeats it on tiles.
local function tiled(width, height, tile_width, tile_height)
  local across = width / (tile_width or width)
  local down = height / (tile_height or tile_width or height)
  return { 0, 0, across, 0, across, down, 0, down }
end

-- A flat floor around the middle, seen from above: `width` along x and `depth`
-- along z. It shows the picture once, with its top far away. With
-- `tile_width` and `tile_depth`, the picture is that large and repeats. With
-- only the first, a tile is as deep as it is wide.
---@param width number
---@param depth number
---@param picture Poly3D.Picture
---@param tile_width? number
---@param tile_depth? number
---@return Poly3D.Mesh
function Poly3D.floor(width, depth, picture, tile_width, tile_depth)
  local x, z = width / 2, depth / 2
  return {
    points = { { -x, 0, z }, { x, 0, z }, { x, 0, -z }, { -x, 0, -z } },
    faces = { { 1, 2, 3, 4, picture = picture, uv = tiled(width, depth, tile_width, tile_depth) } },
  }
end

-- A flat wall that stands on its place, `width` along x and `height` along y, seen
-- from the front: from where z is lower. Turn it with its place's `yaw`. It shows
-- its picture once, or repeats it from the top left, on tiles as a floor has them.
---@param width number
---@param height number
---@param picture Poly3D.Picture
---@param tile_width? number
---@param tile_height? number
---@return Poly3D.Mesh
function Poly3D.wall(width, height, picture, tile_width, tile_height)
  local x = width / 2
  return {
    points = { { -x, height, 0 }, { x, height, 0 }, { x, 0, 0 }, { -x, 0, 0 } },
    faces = { { 1, 2, 3, 4, picture = picture, uv = tiled(width, height, tile_width, tile_height) } },
  }
end

return Poly3D

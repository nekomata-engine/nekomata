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
-- 2. Keep a 3D camera, a table with a position and a direction. It's plain data,
--    so it can live in State and survive live reload. A mesh can too.
--
--      function _init()
--        State = {
--          eye = { x = 0, y = 2, z = -10 }, -- the 3D camera
--          crate = { x = 0, y = 1, z = 5, yaw = 0 },
--          kart = { x = 5, y = 0, z = 3 },
--        }
--      end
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
-- 4. Pictures: a sprite by its number, or an image by its name. Wherever a box, a
--    floor or a wall takes a color, it also takes a table with a picture. A floor
--    lies flat and a wall stands. Both show their picture once, or repeat it, and
--    are meshes like any other. A billboard is a picture that stands at a place
--    and always faces you, for a tree or a kart.
--
--      Poly3D.set_sheet_columns(8) -- how many sprites a row of sprites.png has
--
--      local TRACK = Poly3D.floor(200, 200, { picture = "track" }) -- images/track.png, once
--      local GRASS = Poly3D.floor(900, 900, { picture = 3 }, 4)    -- sprite 3, on tiles of 4 by 4
--      local HEDGE = Poly3D.wall(40, 4, { picture = "hedge" }, 8)  -- on tiles of 8 by 8
--      local CHEST = Poly3D.box(3, 2, 2, { picture = "chest" }, gfx.COLOR_BROWN)
--      local TRACK_PLACE, GRASS_PLACE = { y = 0 }, { y = -0.5 }
--      local HEDGE_PLACE, CHEST_PLACE = { z = 20 }, { x = -3, y = 1 }
--      local TREE_PLACE = { x = -6, z = 6 }
--
--      function _draw()
--        gfx.clear(gfx.COLOR_BLUE)
--        Poly3D.begin(State.eye, FOG)
--        Poly3D.draw(GRASS, GRASS_PLACE)
--        Poly3D.draw(TRACK, TRACK_PLACE)
--        Poly3D.draw(HEDGE, HEDGE_PLACE)
--        Poly3D.draw(CHEST, CHEST_PLACE)
--        Poly3D.billboard("tree", TREE_PLACE, 6) -- 6 units high, standing on its place
--        Poly3D.billboard(5, State.kart, 2)
--        Poly3D.finish()
--      end
--
-- 5. Your own meshes take pictures too, a different one on each face if you like,
--    such as `{ 1, 2, 3, 4, picture = "door" }`. With four corners, start at the
--    picture's top left, and it shows once.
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
-- - The last argument of `draw` and `billboard` is an alpha, from 0 to 1, for
--   water, glass or a ghost: `Poly3D.draw(LAKE, LAKE_PLACE, nil, 0.5)`. What is in
--   front of it hides it, but it hides nothing. So everything see-through is drawn
--   after the rest, in the order you ask for it: start with the farthest.
-- - The horizon is in the middle of the screen while the 3D camera looks straight
--   ahead. Its `horizon` puts it elsewhere, in pixels from the top. Pitch moves it
--   too, but makes walls lean. With `horizon` they stay upright.
-- - A mesh is checked when it's first drawn, and not again. You can move its
--   points and change its colors or `uv` later, but a mistake you make then is an
--   error inside this file. To repeat a sprite that showed once, make a new mesh.
-- - `draw` copies what it needs, so one mesh can change between two draws of a
--   frame. To shade faces by the way they point, set their colors before each draw.
-- - To make a floor or a wall of repeated tiles scroll, move its place by less than
--   one tile, such as `z = -(distance % 4)` with tiles of 4. The jump back doesn't
--   show.
-- - Drawing makes no new tables, so keep your places and your fog in tables too,
--   as above, instead of writing them out in `_draw`.
-- - A billboard's place is the middle of its picture's bottom. It isn't turned:
--   the picture is always flat to the screen, so looking down from above doesn't
--   make it shorter. When the 3D camera rolls, it leans with the scene. All of
--   it is at one distance, and it goes away as a whole when that is below 1.
-- - Everything with one picture goes to the engine in one batch, and so do all
--   sprites together. Only a sprite that repeats on a face has a batch of its own.
--   A few more batches cost next to nothing.
-- - See-through pixels of a picture show what is behind them, so a wall can be a
--   fence. Say `both_sides = true` on its mesh to see it from behind too.
-- - A viewer who walks has to keep about 1.6 away from walls, or the cut at 1
--   opens a hole in them. More if the zoom is lower.
-- - Two floors at one height flicker where they overlap, so put one a bit lower.
-- - The matrices work without the rest. For a part that hangs on another, such as
--   a turret on a tank, combine two and draw the mesh there: `draw` also takes
--   a matrix as the place. To do that in `_draw` without new tables, give each
--   function one more table at the end, which its matrix goes into.
--
--      local TANK_PLACE = { x = -3, z = 9, yaw = 0.5 }
--      local TURRET_PLACE = Poly3D.combine(Poly3D.turn(0, 1.2, 0), Poly3D.place(TANK_PLACE))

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
---@field horizon? number how many pixels from the top of the screen the point straight ahead is. Half the screen's height when left out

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

---@class Poly3D.Surface what a floor, a wall or the side of a box shows, when it isn't a plain color
---@field picture Poly3D.Picture
---@field color? integer its tint, a gfx.COLOR_* constant
---@field uv? number[] as in Poly3D.Face. The whole picture when left out

---@class Poly3D.Fog
---@field color integer the color that far things fade into
---@field from number the distance where that starts
---@field to number the distance where only the color is left

------------------------------------------------------------------ mistakes
-- Each is an error at the line in the game that called the library.

local function check(passed, message)
  if not passed then error("poly3d: " .. message, 3) end
end

local function is_number_or_nil(value)
  return value == nil or type(value) == "number"
end

local PLACE_FIELDS = { "x", "y", "z", "pitch", "yaw", "roll", "scale" }
local CAMERA_FIELDS = { "x", "y", "z", "pitch", "yaw", "roll", "zoom", "horizon" }

-- Looks at the fields of a place or a 3D camera. `draw` and `billboard` run for
-- each object, so they only do this once their maths has failed.
local function check_fields(t, owner, fields)
  for _, field in ipairs(fields) do
    if not is_number_or_nil(t[field]) then
      error(("poly3d: the %s's %s isn't a number"):format(owner, field), 3)
    end
  end
end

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

local function matrix_of(place, into)
  local m = Poly3D.turn(place.pitch or 0, place.yaw or 0, place.roll or 0, into)
  local scale = place.scale or 1
  m[1], m[2], m[3], m[4] = m[1] * scale, m[2] * scale, m[3] * scale, place.x or 0
  m[5], m[6], m[7], m[8] = m[5] * scale, m[6] * scale, m[7] * scale, place.y or 0
  m[9], m[10], m[11], m[12] = m[9] * scale, m[10] * scale, m[11] * scale, place.z or 0
  return m
end

-- The matrix of a place: it scales, turns, then moves.
---@param place Poly3D.Place
---@param into? Poly3D.Matrix
---@return Poly3D.Matrix
function Poly3D.place(place, into)
  check(type(place) == "table", "place needs a place, a table with x, y and z")
  check_fields(place, "place", PLACE_FIELDS)
  return matrix_of(place, into)
end

-- Whether a matrix turns left into right, as in a mirror.
local function mirrors(m)
  return m[1] * (m[6] * m[11] - m[7] * m[10]) - m[2] * (m[5] * m[11] - m[7] * m[9])
    + m[3] * (m[5] * m[10] - m[6] * m[9]) < 0
end

------------------------------------------------------------------- drawing

-- Work tables, kept from frame to frame so that drawing makes no garbage.
-- `view` takes a point of the scene onto the screen, and `onto_screen` a point of
-- the mesh being drawn.
local view, turned, lens, onto_screen = {}, {}, {}, {}
-- Each point of the mesh being drawn: its distance, and its place on screen.
-- One nearer than NEAR has that place still multiplied by its distance.
local xs, ys, distances = {}, {}, {}
-- The corners that are left of a face once it's cut.
local cut_x, cut_y, cut_d, cut_u, cut_v = {}, {}, {}, {}, {}

-- The batches that were ever drawn, by their picture. One more is for the faces
-- without a picture, and one for the whole sheet: it holds all sprites, except
-- those that repeat on a face. A batch has the flat table for `gfx.tri_batch`,
-- its options, how many of the table's numbers are in use, and how many pixels
-- a u and a v of 1 are.
local batches = {}
local FLAT, SHEET = {}, {} -- the keys of those two
-- The see-through batches that were ever drawn: a list for each picture. Unlike
-- the others, a picture can need several in a frame, because they are drawn in the
-- order the game asks for.
local see_through_batches = {}
-- The batches that this frame uses, in the order they came up. The see-through
-- ones are apart, because they are drawn last.
local frame_batches, batch_count = {}, 0
local frame_see_through, see_through_count = {}, 0
local frame = 0
local is_drawing = false

-- The batch being filled, and what it's for. The rest is its own fields, kept
-- here while it's filled, because that is faster.
local batch, chosen
local chosen_alpha = 1
local triangles, used, u_size, v_size = {}, 0, 0, 0

-- A copy of the scene's fog, or nil. The engine refuses a table with more fields.
local fog
local fog_copy = {}
local sheet_columns -- set by the game
-- For the billboards: the 3D camera's zoom, and which way their right side goes
-- on screen, as x and y of length 1.
local zoom, right_x, right_y = 1, 1, 0

-- The part of the scene that shows, in game-space pixels.
local left, top, right, bottom = 0, 0, 0, 0

-- The meshes that were found to be in order, so that each is looked at once. Each
-- has a table of its faces that show a sprite without repeating it, and that
-- sprite: those can share the sheet's batch.
local checked = setmetatable({}, { __mode = "k" })

-- What is wrong with a picture, or nil.
local function problem_with_picture(picture)
  if type(picture) == "string" then return nil end
  if type(picture) ~= "number" then return "a picture is a sprite's number or an image's name" end
  if picture < 1 or picture % 1 ~= 0 then return "a sprite's number is a whole one, from 1 up" end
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
  for i = 1, #mesh.points do
    local point = mesh.points[i]
    for axis = 1, 3 do
      if type(point) ~= "table" or type(point[axis]) ~= "number" then
        return ("point %d needs three numbers"):format(i)
      end
    end
  end
  for i = 1, #mesh.faces do
    local face = mesh.faces[i]
    if type(face) ~= "table" or #face ~= 3 and #face ~= 4 then
      return ("face %d needs three or four corners"):format(i)
    end
    for _, corner in ipairs(face) do
      if not mesh.points[corner] then return ("face %d has no point %s"):format(i, tostring(corner)) end
    end
    if not is_number_or_nil(face.color) then return ("face %d: a color is a number"):format(i) end
    if face.picture == nil then
      if not face.color then return ("face %d needs a color or a picture"):format(i) end
    else
      local problem = problem_with_picture(face.picture)
      if problem then return ("face %d: %s"):format(i, problem) end
      if not fits(face.uv, #face) then
        return ("face %d needs a uv with two numbers for each corner"):format(i)
      end
    end
  end
end

-- The faces of a mesh that show a sprite without repeating it, each with that sprite.
local function faces_with_one_sprite(mesh)
  local found = {}
  for _, face in ipairs(mesh.faces) do
    local is_inside = type(face.picture) == "number"
    for _, value in ipairs(face.uv or {}) do is_inside = is_inside and value >= 0 and value <= 1 end
    if is_inside then found[face] = face.picture end
  end
  return found
end

-- Tells how many sprites a row of sprites.png has: its width divided by
-- `sprite_size`. A game that draws sprites calls it once, outside its functions.
---@param columns integer
function Poly3D.set_sheet_columns(columns)
  check(type(columns) == "number" and columns >= 1 and columns % 1 == 0,
    "set_sheet_columns needs a whole number, how many sprites a row of sprites.png has")
  sheet_columns = columns
end

local function zoom_of(camera)
  return camera.zoom or neko.GAME_W / 2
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
  Poly3D.perspective(zoom_of(camera), neko.GAME_W / 2, camera.horizon or neko.GAME_H / 2, lens)
  return Poly3D.combine(m, lens, into)
end

-- Starts a frame's scene, seen from `camera`. If you move the whole picture
-- with `gfx.camera`, do that first.
---@param camera Poly3D.Camera
---@param scene_fog? Poly3D.Fog
function Poly3D.begin(camera, scene_fog)
  check(type(camera) == "table", "begin needs a 3D camera, a table with x, y and z")
  check_fields(camera, "3D camera", CAMERA_FIELDS)
  fog = nil
  if scene_fog then
    local is_fog = type(scene_fog) == "table"
    local color, from, to = is_fog and scene_fog.color, is_fog and scene_fog.from, is_fog and scene_fog.to
    check(type(color) == "number" and type(from) == "number" and type(to) == "number",
      "a fog needs three numbers: color, from and to")
    check(from >= 0 and to > from, "a fog's from is 0 or more, and its to is more than that")
    fog = fog_copy
    fog.color, fog.from, fog.to = color, from, to
  end
  view_from(camera, view)
  left, top = gfx.camera()
  gfx.camera(left, top) -- asking for it had put it back to 0, 0
  right, bottom = left + neko.GAME_W, top + neko.GAME_H
  -- A billboard leans with the scene, and hangs upside down if the scene does.
  local roll, way_up = camera.roll or 0, math.cos(camera.pitch or 0) < 0 and -1 or 1
  zoom, right_x, right_y = zoom_of(camera), math.cos(roll) * way_up, -math.sin(roll) * way_up
  frame, batch_count, see_through_count = frame + 1, 0, 0
  batch, chosen, chosen_alpha = nil, nil, 1
  is_drawing = true
end

-- Where a sprite is in sprites.png, in pixels.
local function cell_of(index)
  local size = neko.SPRITE_SIZE
  local column = (index - 1) % sheet_columns
  return column * size, (index - 1 - column) / sheet_columns * size
end

-- How large a picture is, in pixels. The sheet counts in sprites.
local function size_of(picture)
  if type(picture) == "number" or picture == SHEET then return neko.SPRITE_SIZE, neko.SPRITE_SIZE end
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
    options.sheet, options.rect = true, {}
  end
  return { triangles = {}, options = options }
end

local function solid_batch(picture)
  local found = batches[picture]
  if not found then
    found = new_batch(picture)
    batches[picture] = found
  end
  return found
end

-- A see-through batch of this picture that the frame doesn't use yet.
local function unused_see_through_batch(picture)
  local list = see_through_batches[picture]
  if not list then
    list = {}
    see_through_batches[picture] = list
  end
  for i = 1, #list do
    if list[i].frame ~= frame then return list[i] end
  end
  list[#list + 1] = new_batch(picture)
  return list[#list]
end

-- Makes what is drawn next this see-through. 1 is solid.
local function choose_alpha(alpha)
  if alpha == chosen_alpha then return end
  if batch then batch.used = used end
  batch, chosen, chosen_alpha = nil, nil, alpha
end

-- Makes `add` put its triangles into a batch of this picture.
local function choose(picture)
  if batch then batch.used = used end
  local is_solid = chosen_alpha >= 1
  batch, chosen = is_solid and solid_batch(picture) or unused_see_through_batch(picture), picture
  if batch.frame ~= frame then
    batch.frame, batch.used, batch.options.fog = frame, 0, fog
    if is_solid then
      batch_count = batch_count + 1
      frame_batches[batch_count] = batch
    else
      batch.options.alpha = chosen_alpha
      see_through_count = see_through_count + 1
      frame_see_through[see_through_count] = batch
    end
    -- Asked again in each frame, because live reload can bring another image,
    -- and the game another number of columns.
    batch.u_size, batch.v_size = size_of(picture)
    local rect = batch.options.rect
    if rect then
      rect.x, rect.y = cell_of(picture)
      rect.w, rect.h = batch.u_size, batch.v_size
    end
  end
  triangles, used, u_size, v_size = batch.triangles, batch.used, batch.u_size, batch.v_size
end

-- Chooses the batch of a face, and returns where its picture starts in there, in
-- pixels. `one_sprite` is the table that `checked` has for the face's mesh.
local function choose_for(face, one_sprite)
  local picture = face.picture or FLAT
  if one_sprite[face] == picture then
    if chosen ~= SHEET then choose(SHEET) end
    return cell_of(picture)
  end
  if chosen ~= picture then choose(picture) end
  return 0, 0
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
-- left, which has up to five corners. `front` is as in `draw`.
local function add_cut(face, color, both_sides, front, one_sprite)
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
  local area = 0
  local low_x, high_x, low_y, high_y = x1, x1, y1, y1
  for i = 2, n do
    local x, y = cut_x[i], cut_y[i]
    low_x, high_x = math.min(low_x, x), math.max(high_x, x)
    low_y, high_y = math.min(low_y, y), math.max(high_y, y)
    if i < n then area = area + (x - x1) * (cut_y[i + 1] - y1) - (y - y1) * (cut_x[i + 1] - x1) end
  end
  if area * front <= 0 and not both_sides then return end
  if high_x < left or low_x > right or high_y < top or low_y > bottom then return end

  local from_u, from_v = choose_for(face, one_sprite)
  for i = 1, n do cut_u[i], cut_v[i] = from_u + cut_u[i] * u_size, from_v + cut_v[i] * v_size end
  for i = 2, n - 1 do
    add(x1, y1, d1, cut_u[1], cut_v[1],
      cut_x[i], cut_y[i], cut_d[i], cut_u[i], cut_v[i],
      cut_x[i + 1], cut_y[i + 1], cut_d[i + 1], cut_u[i + 1], cut_v[i + 1], color)
  end
end

-- What takes a mesh at this place onto the screen, and whether it mirrors.
local function matrix_onto_screen(place)
  local matrix, is_mirrored = place, nil
  if place[1] then
    is_mirrored = mirrors(place)
  else
    matrix, is_mirrored = matrix_of(place, onto_screen), (place.scale or 1) < 0
  end
  return Poly3D.combine(matrix, view, onto_screen), is_mirrored
end

-- Draws `mesh` at a place: a table with `x, y, z` and so on, or a matrix.
-- `color` replaces the colors of all its faces, for a flash or a shadow. On a
-- picture it's the tint. With an `alpha` below 1 it's see-through.
---@param mesh Poly3D.Mesh
---@param place Poly3D.Place|Poly3D.Matrix
---@param color? integer a gfx.COLOR_* constant
---@param alpha? number 0 to 1. 1 when left out
function Poly3D.draw(mesh, place, color, alpha)
  check(is_drawing, "call begin before draw")
  check(type(place) == "table", "draw needs a place, a table with x, y and z")
  if color then check(type(color) == "number", "draw's color isn't a number") end
  if alpha then check(type(alpha) == "number", "draw's alpha isn't a number") end
  local one_sprite = checked[mesh]
  if not one_sprite then
    local problem = problem_with(mesh)
    check(not problem, problem)
    one_sprite = faces_with_one_sprite(mesh)
    checked[mesh] = one_sprite
  end

  local passed, m, is_mirrored = pcall(matrix_onto_screen, place)
  if not passed then
    check(not place[1], "a matrix needs 12 numbers")
    check_fields(place, "place", PLACE_FIELDS)
  end
  -- The area of a face on screen is above 0 when its corners go around clockwise.
  -- Times `front`, it is above 0 when the face is seen from the front.
  local front = is_mirrored and -1 or 1

  -- Every point once, though several faces share it.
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
  if not is_in_front or alpha and alpha <= 0 then return end
  choose_alpha(alpha or 1)

  local left, top, right, bottom = left, top, right, bottom
  local faces, both_sides = mesh.faces, mesh.both_sides
  for i = 1, #faces do
    local face = faces[i]
    local a, b, c, d = face[1], face[2], face[3], face[4]
    local e = d or c -- the last corner
    local ad, bd, cd, ed = distances[a], distances[b], distances[c], distances[e]
    if ad >= NEAR and bd >= NEAR and cd >= NEAR and ed >= NEAR then
      local ax, ay, bx, by, cx, cy, ex, ey = xs[a], ys[a], xs[b], ys[b], xs[c], ys[c], xs[e], ys[e]
      local area = (cx - ax) * (ey - by) - (cy - ay) * (ex - bx)
      if (area * front > 0 or both_sides)
        and (ax >= left or bx >= left or cx >= left or ex >= left)
        and (ax <= right or bx <= right or cx <= right or ex <= right)
        and (ay >= top or by >= top or cy >= top or ey >= top)
        and (ay <= bottom or by <= bottom or cy <= bottom or ey <= bottom) then
        -- In the batch of its own picture already, it starts at 0, 0.
        local from_u, from_v = 0, 0
        if (face.picture or FLAT) ~= chosen then from_u, from_v = choose_for(face, one_sprite) end
        local tint = color or face.color or NO_TINT
        local uv = face.uv or WHOLE_PICTURE
        local wide, high = u_size, v_size
        local au, av = from_u + uv[1] * wide, from_v + uv[2] * high
        local bu, bv = from_u + uv[3] * wide, from_v + uv[4] * high
        local cu, cv = from_u + uv[5] * wide, from_v + uv[6] * high
        add(ax, ay, ad, au, av, bx, by, bd, bu, bv, cx, cy, cd, cu, cv, tint)
        if d then
          add(ax, ay, ad, au, av, cx, cy, cd, cu, cv, ex, ey, ed, from_u + uv[7] * wide, from_v + uv[8] * high, tint)
        end
      end
    elseif ad >= NEAR or bd >= NEAR or cd >= NEAR or ed >= NEAR then
      add_cut(face, color or face.color or NO_TINT, both_sides, front, one_sprite)
    end
  end
end

-- Stands a picture at a place, always facing the viewer: a sprite's number, or
-- an image's name. The middle of its bottom is at the place's `x, y, z`. It is
-- `height` high, times the place's `scale`, and as wide as the picture asks for.
-- `color` is its tint, `is_mirrored` swaps its left and right, and with an `alpha`
-- below 1 it's see-through.
---@param picture Poly3D.Picture
---@param place Poly3D.Place it isn't turned: a billboard has no pitch, yaw or roll
---@param height number
---@param color? integer a gfx.COLOR_* constant
---@param is_mirrored? boolean
---@param alpha? number 0 to 1. 1 when left out
function Poly3D.billboard(picture, place, height, color, is_mirrored, alpha)
  check(is_drawing, "call begin before billboard")
  local problem = problem_with_picture(picture)
  check(not problem, problem)
  check(type(place) == "table" and not place[1], "billboard needs a place, a table with x, y and z")
  check(type(height) == "number", "billboard needs a height")
  if color then check(type(color) == "number", "billboard's color isn't a number") end
  if alpha then check(type(alpha) == "number", "billboard's alpha isn't a number") end

  local scale = place.scale or 1
  local passed, foot_x, foot_y, d = pcall(Poly3D.apply, view, place.x or 0, place.y or 0, place.z or 0)
  if not passed or type(scale) ~= "number" then check_fields(place, "place", PLACE_FIELDS) end
  if d < NEAR or alpha and alpha <= 0 then return end
  foot_x, foot_y = foot_x / d, foot_y / d
  local u, v, width_px, height_px = 0, 0, size_of(picture)
  local high = height * scale * zoom / d
  local wide = high * width_px / height_px
  local reach = high + wide
  if foot_x + reach < left or foot_x - reach > right or foot_y + reach < top or foot_y - reach > bottom then return end

  choose_alpha(alpha or 1)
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

-- Hands the first `length` batches of a list to the engine. Returns how many
-- triangles they have.
local function hand_over(list, length)
  local count = 0
  for i = 1, length do
    local done = list[i]
    local values = done.triangles
    -- The engine draws the whole table, so what an earlier frame left has to go.
    for n = #values, done.used + 1, -1 do values[n] = nil end
    -- Looked up here each time: the engine gives `_draw` its own drawing functions.
    gfx.tri_batch(values, done.options)
    count = count + done.used / 16
  end
  return math.floor(count)
end

-- Draws everything since `begin`, and returns the number of triangles.
---@return integer
function Poly3D.finish()
  check(is_drawing, "call begin before finish")
  is_drawing = false
  if batch then batch.used = used end
  -- A see-through batch only shows what was drawn before it.
  local solid = hand_over(frame_batches, batch_count)
  return solid + hand_over(frame_see_through, see_through_count)
end

-- Where the point x, y, z of the scene is on screen, and its distance. Returns
-- nil when it's nearer than 1 or behind the viewer. It works in `_update` too.
---@param camera Poly3D.Camera
---@return number? x
---@return number? y
---@return number? distance
function Poly3D.to_screen(camera, x, y, z)
  check(type(camera) == "table", "to_screen needs a 3D camera, a table with x, y and z")
  check_fields(camera, "3D camera", CAMERA_FIELDS)
  check(type(x) == "number" and type(y) == "number" and type(z) == "number",
    "to_screen needs a point, as three numbers after the 3D camera")
  local across, down, distance = Poly3D.apply(view_from(camera, onto_screen), x, y, z)
  if distance < NEAR then return nil end
  return across / distance, down / distance, distance
end

------------------------------------------------------------- ready-made meshes

-- Each takes what it shows as a color, a gfx.COLOR_* constant, or as a table with
-- a picture: `{ picture = "crate" }`. A `color` in there is the tint, and `uv` is
-- as in a face.

local function are_sizes(a, b, c)
  return type(a) == "number" and type(b) == "number" and type(c) == "number"
end

local function is_surface(surface)
  return type(surface) == "number" or type(surface) == "table" and surface.picture ~= nil
end

-- A face that shows a surface. `uv` is for a picture that has none of its own.
local function face_of(a, b, c, d, surface, uv)
  if type(surface) == "number" then return { a, b, c, d, color = surface } end
  return { a, b, c, d, picture = surface.picture, color = surface.color, uv = surface.uv or uv }
end

-- A box around the middle, `width` along x, `height` along y and `depth` along
-- z. `front` is for its front and back, `side` for its left and right, and `top`
-- for its top and bottom. Without the last two, it's all like the front. Its
-- faces are in the order front, back, left, right, top, bottom.
---@param width number
---@param height number
---@param depth number
---@param front integer|Poly3D.Surface
---@param side? integer|Poly3D.Surface
---@param top? integer|Poly3D.Surface
---@return Poly3D.Mesh
function Poly3D.box(width, height, depth, front, side, top)
  side, top = side or front, top or front
  check(are_sizes(width, height, depth), "box needs a width, a height and a depth")
  check(is_surface(front) and is_surface(side) and is_surface(top),
    "box needs a color, or a table with a picture, for its sides")
  local x, y, z = width / 2, height / 2, depth / 2
  return {
    points = {
      { -x, y, -z }, { x, y, -z }, { x, -y, -z }, { -x, -y, -z },
      { -x, y, z }, { x, y, z }, { x, -y, z }, { -x, -y, z },
    },
    faces = {
      face_of(1, 2, 3, 4, front), face_of(6, 5, 8, 7, front),
      face_of(5, 1, 4, 8, side), face_of(2, 6, 7, 3, side),
      face_of(5, 6, 2, 1, top), face_of(4, 3, 7, 8, top),
    },
  }
end

local function are_tiles(width, height)
  return (width == nil or type(width) == "number" and width > 0)
    and (height == nil or type(height) == "number" and height > 0)
end

-- The uv of a rectangle that shows a picture once, or repeats it on tiles.
local function tiled(width, height, tile_width, tile_height)
  local across = width / (tile_width or width)
  local down = height / (tile_height or tile_width or height)
  return { 0, 0, across, 0, across, down, 0, down }
end

-- A flat floor around the middle, seen from above: `width` along x and `depth`
-- along z. It shows a picture once, with its top far away. With
-- `tile_width` and `tile_depth`, the picture is that large and repeats. With
-- only the first, a tile is as deep as it is wide.
---@param width number
---@param depth number
---@param surface integer|Poly3D.Surface
---@param tile_width? number
---@param tile_depth? number
---@return Poly3D.Mesh
function Poly3D.floor(width, depth, surface, tile_width, tile_depth)
  check(are_sizes(width, depth, 0), "floor needs a width and a depth")
  check(is_surface(surface), "floor needs a color, or a table with a picture")
  check(are_tiles(tile_width, tile_depth), "a tile's size is above 0")
  local x, z = width / 2, depth / 2
  return {
    points = { { -x, 0, z }, { x, 0, z }, { x, 0, -z }, { -x, 0, -z } },
    faces = { face_of(1, 2, 3, 4, surface, tiled(width, depth, tile_width, tile_depth)) },
  }
end

-- A flat wall that stands on its place, `width` along x and `height` along y, seen
-- from the front: from where z is lower. Turn it with its place's `yaw`. It shows
-- a picture once, or repeats it from the top left, on tiles as a floor has them.
---@param width number
---@param height number
---@param surface integer|Poly3D.Surface
---@param tile_width? number
---@param tile_height? number
---@return Poly3D.Mesh
function Poly3D.wall(width, height, surface, tile_width, tile_height)
  check(are_sizes(width, height, 0), "wall needs a width and a height")
  check(is_surface(surface), "wall needs a color, or a table with a picture")
  check(are_tiles(tile_width, tile_height), "a tile's size is above 0")
  local x = width / 2
  return {
    points = { { -x, height, 0 }, { x, height, 0 }, { x, 0, 0 }, { -x, 0, 0 } },
    faces = { face_of(1, 2, 3, 4, surface, tiled(width, height, tile_width, tile_height)) },
  }
end

return Poly3D

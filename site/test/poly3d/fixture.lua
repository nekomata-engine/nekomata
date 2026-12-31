-- What the tests share: a recorder in place of `gfx.tri_batch`. The screen is
-- 320x180, so its middle is 160, 90, and the 3D camera's zoom is 160.
--
-- The pictures beside this file: `road` is 64x32, `tree` is 16x32, and the sheet
-- has two rows of four sprites, 16x16 each.

local Expect = require("expect")
local Poly3D = require("poly3d")

Poly3D.set_sheet_columns(4)

local Fixture = {}

-- `gfx.camera` as `_draw` has it: it returns where it was, and goes to 0, 0
-- without arguments. The tests run in `_init`, which has none.
local camera_x, camera_y = 0, 0
---@diagnostic disable-next-line: duplicate-set-field
function gfx.camera(x, y)
  local old_x, old_y = camera_x, camera_y
  camera_x, camera_y = x or 0, y or 0
  return old_x, old_y
end

-- The engine's flat table, taken apart: 16 numbers for each triangle.
local function read(triangles)
  local list = {}
  for i = 1, #triangles, 16 do
    local triangle = { color = triangles[i + 15] }
    for corner = 0, 2 do
      local at = i + corner * 5
      triangle[corner + 1] = {
        x = triangles[at], y = triangles[at + 1], distance = triangles[at + 2],
        u = triangles[at + 3], v = triangles[at + 4],
      }
    end
    table.insert(list, triangle)
  end
  return list
end

-- What a batch draws: an image by its name, one repeated "cell" of the sheet, the
-- whole "sheet", or "flat" colors.
local function source_of(options)
  return options.image or options.rect and "cell" or options.sheet and "sheet" or "flat"
end

-- Calls `draw`, and returns the batches it handed over, each a list of
-- triangles with the batch's `source` and `options`, and its own table, `raw`.
function Fixture.record(draw)
  local batches = {}
  local tri_batch = gfx.tri_batch
  ---@diagnostic disable-next-line: duplicate-set-field
  gfx.tri_batch = function(triangles, options)
    tri_batch(triangles, options) -- raises what the engine refuses
    local batch = read(triangles)
    batch.source, batch.options, batch.raw = source_of(options), options, triangles
    table.insert(batches, batch)
  end
  local passed, problem = pcall(draw)
  gfx.tri_batch = tri_batch
  if not passed then error(problem, 0) end
  return batches
end

-- Records a scene seen from `camera`. `draw` runs between begin and finish.
function Fixture.scene(camera, draw)
  return Fixture.record(function()
    Poly3D.begin(camera)
    draw()
    Poly3D.finish()
  end)
end

-- Draws a mesh of one texture, and returns its triangles.
function Fixture.drawn(mesh, place, camera)
  local batches = Fixture.scene(camera or {}, function() Poly3D.draw(mesh, place) end)
  if #batches > 1 then error("the mesh has more than one texture", 2) end
  return batches[1] or {}
end

-- The texture's pixel that a list of triangles shows at x, y on screen, worked out
-- as the graphics card does it: u / distance, v / distance and 1 / distance
-- change evenly across the screen. Returns nil where no triangle is, and fails
-- where two overlap.
function Fixture.texture_at(triangles, x, y)
  local u, v
  for _, triangle in ipairs(triangles) do
    local a, b, c = triangle[1], triangle[2], triangle[3]
    local area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    local of_b = ((x - a.x) * (c.y - a.y) - (y - a.y) * (c.x - a.x)) / area
    local of_c = ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / area
    local of_a = 1 - of_b - of_c
    if of_a >= 0 and of_b >= 0 and of_c >= 0 then
      local is_on_edge = math.min(of_a, of_b, of_c) < 1e-9 -- so two may share it
      if u and not is_on_edge then error(("two triangles at %g, %g"):format(x, y), 2) end
      of_a, of_b, of_c = of_a / a.distance, of_b / b.distance, of_c / c.distance
      local whole = of_a + of_b + of_c
      u = (of_a * a.u + of_b * b.u + of_c * c.u) / whole
      v = (of_a * a.v + of_b * b.v + of_c * c.v) / whole
    end
  end
  return u, v
end

-- Fails unless the triangles show the texture's pixel u, v at x, y on screen.
function Fixture.expect_texture(triangles, x, y, wanted_u, wanted_v)
  local u, v = Fixture.texture_at(triangles, x, y)
  Expect.near(u, wanted_u, ("u at %g, %g"):format(x, y))
  Expect.near(v, wanted_v, ("v at %g, %g"):format(x, y))
end

-- Fails on a function or a metatable anywhere in `data`.
function Fixture.expect_plain_data(data)
  if type(data) == "function" or getmetatable(data) and type(data) == "table" then error("not plain data", 2) end
  if type(data) ~= "table" then return end
  for key, value in pairs(data) do
    Fixture.expect_plain_data(key)
    Fixture.expect_plain_data(value)
  end
end

-- Calls `visit` with each corner of a list of triangles.
function Fixture.each_corner(triangles, visit)
  for _, triangle in ipairs(triangles) do
    for corner = 1, 3 do visit(triangle[corner]) end
  end
end

-- The smallest and the largest of a corner's field, over a list of triangles.
function Fixture.range(triangles, field)
  local low, high = math.huge, -math.huge
  Fixture.each_corner(triangles, function(corner)
    low, high = math.min(low, corner[field]), math.max(high, corner[field])
  end)
  return low, high
end

return Fixture

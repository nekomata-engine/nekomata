-- What the tests share: a recorder in place of `gfx.tri_batch`. The screen is
-- 320x180, so its middle is 160, 90, and the 3D camera's zoom is 160.

local Poly3D = require("poly3d")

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
      triangle[corner + 1] = { x = triangles[at], y = triangles[at + 1], distance = triangles[at + 2] }
    end
    table.insert(list, triangle)
  end
  return list
end

-- Calls `draw`, and returns the batches it handed over, each a list of
-- triangles with the batch's `options` and its own table, `raw`.
function Fixture.record(draw)
  local batches = {}
  local tri_batch = gfx.tri_batch
  ---@diagnostic disable-next-line: duplicate-set-field
  gfx.tri_batch = function(triangles, options)
    tri_batch(triangles, options) -- raises what the engine refuses
    local batch = read(triangles)
    batch.raw, batch.options = triangles, options
    table.insert(batches, batch)
  end
  local passed, problem = pcall(draw)
  gfx.tri_batch = tri_batch
  if not passed then error(problem, 0) end
  return batches
end

-- Draws one mesh, and returns its triangles.
function Fixture.drawn(mesh, place, camera)
  local batches = Fixture.record(function()
    Poly3D.begin(camera or {})
    Poly3D.draw(mesh, place)
    Poly3D.finish()
  end)
  return batches[1] or {}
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

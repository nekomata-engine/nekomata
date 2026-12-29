-- Billboards: pictures that stand at a point of the scene and face the viewer.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local RED = gfx.COLOR_RED

local tests = {}

-- Draws one billboard, and returns its triangles.
local function drawn(camera, ...)
  local arguments = { n = select("#", ...), ... }
  local batches = Fixture.record(function()
    Poly3D.begin(camera)
    Poly3D.billboard(arguments[1], arguments[2], arguments[3], arguments[4], arguments[5])
    Poly3D.finish()
  end)
  return batches[1] or {}
end

local function expect_edges(triangles, left, right, top, bottom)
  local low_x, high_x = Fixture.range(triangles, "x")
  local low_y, high_y = Fixture.range(triangles, "y")
  Expect.near(low_x, left, "left")
  Expect.near(high_x, right, "right")
  Expect.near(low_y, top, "top")
  Expect.near(high_y, bottom, "bottom")
end

tests["a billboard stands on its place, as wide as its picture asks for"] = function()
  -- At a distance of 10, one unit is 16 pixels. The tree is twice as high as wide.
  local tree = drawn({}, "tree", { x = 1, y = -2, z = 10 }, 4)
  Expect.equal(#tree, 2, "triangles")
  Expect.equal(tree.options.image, "tree", "the image")
  Expect.equal(tree[1].color, gfx.COLOR_TRUE_WHITE, "the tint")
  expect_edges(tree, 176 - 16, 176 + 16, 122 - 64, 122)
end

tests["twice as far away, it is half as large"] = function()
  local near = drawn({}, "tree", { z = 10 }, 4)
  local far = drawn({}, "tree", { z = 20 }, 4)
  expect_edges(near, 144, 176, 26, 90)
  expect_edges(far, 152, 168, 58, 90)
end

tests["the place's scale makes it larger"] = function()
  expect_edges(drawn({}, "tree", { z = 20, scale = 2 }, 4), 144, 176, 26, 90)
end

tests["it shows its whole picture upright, or mirrored"] = function()
  local tree = drawn({}, "tree", { z = 10 }, 4)
  local u, v = Fixture.texture_at(tree, 148, 34) -- an eighth in from the top left
  Expect.near(u, 2, "u")
  Expect.near(v, 4, "v")
  local mirrored = drawn({}, "tree", { z = 10 }, 4, nil, true)
  u, v = Fixture.texture_at(mirrored, 148, 34)
  Expect.near(u, 14, "u, mirrored")
  Expect.near(v, 4, "v, mirrored")
end

tests["a sprite's billboard shows its cell of the sheet"] = function()
  local sprite = drawn({}, 7, { z = 10 }, 2, RED)
  Expect.equal(sprite.options.sheet, true, "the sheet")
  Expect.equal(sprite[1].color, RED, "the tint")
  expect_edges(sprite, 144, 176, 58, 90)
  -- The seventh is the third one of the second row.
  local u, v = Fixture.texture_at(sprite, 144 + 6, 58 + 4)
  Expect.near(u, 32 + 3, "u")
  Expect.near(v, 16 + 2, "v")
end

tests["it faces the viewer from every side, at one distance"] = function()
  for _, camera in ipairs({
    { x = -10, yaw = math.pi / 2 }, { z = 10, yaw = math.pi }, { y = 10, pitch = -math.pi / 2 }, { x = 8, z = 6, yaw = -math.atan(8 / 6) - math.pi / 2 },
  }) do
    -- The last one stands to the side of the view, and still isn't narrower.
    local tree = drawn(camera, "tree", {}, 4)
    local low_x, high_x = Fixture.range(tree, "x")
    local low_y, high_y = Fixture.range(tree, "y")
    local nearest, farthest = Fixture.range(tree, "distance")
    Expect.equal(nearest, farthest, "the distance of all corners")
    Expect.near(high_x - low_x, 2 * 160 / nearest, "width")
    Expect.near(high_y - low_y, 4 * 160 / nearest, "height")
  end
end

-- From the picture's bottom left to its top left, on screen.
local function up_of(tree)
  local top, bottom
  Fixture.each_corner(tree, function(corner)
    if corner.u == 0 and corner.v == 0 then top = corner end
    if corner.u == 0 and corner.v > 0 then bottom = corner end
  end)
  return top.x - bottom.x, top.y - bottom.y
end

tests["it leans with the scene when the 3D camera rolls"] = function()
  for _, camera in ipairs({
    { roll = 0.5 }, { roll = -2 }, { roll = 0.5, yaw = 1, pitch = -0.4 }, { roll = 0.3, pitch = 2.5 },
  }) do
    -- Straight ahead of the viewer, 10 away.
    local x, y, z = Poly3D.apply(Poly3D.place(camera), 0, 0, 10)
    local up_x, up_y = up_of(drawn(camera, "tree", { x = x, y = y, z = z }, 4))
    -- A small step up in the scene goes the same way on screen.
    local step_x, step_y = Poly3D.to_screen(camera, x, y + 0.0001, z)
    step_x, step_y = step_x - 160, step_y - 90
    local length = math.sqrt(step_x ^ 2 + step_y ^ 2)
    Expect.equal(math.abs(up_x - step_x / length * 64) < 0.01, true, "x of its top, " .. up_x)
    Expect.equal(math.abs(up_y - step_y / length * 64) < 0.01, true, "y of its top, " .. up_y)
  end
end

tests["one that is too near, behind the viewer or outside the view gives nothing"] = function()
  for name, place in pairs({
    near = { z = 0.9 }, behind = { z = -10 }, left = { x = -20, z = 10 }, below = { y = -20, z = 10 }, above = { y = 20, z = 10 },
  }) do
    Expect.equal(#drawn({}, "tree", place, 4), 0, name)
  end
  Expect.equal(#drawn({}, "tree", { y = -7, z = 10 }, 4), 2, "with its foot below the view")
  Expect.equal(#drawn({}, "tree", { x = 10.5, z = 10 }, 4), 2, "with its foot beside the view")
end

return tests

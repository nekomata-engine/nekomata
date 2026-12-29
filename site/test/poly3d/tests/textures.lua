-- Pictures on the faces of a mesh: hand-written ones, boxes and walls.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local drawn, expect_texture = Fixture.drawn, Fixture.expect_texture

local tests = {}

-- Draws meshes at the middle of the scene, and returns the batches by their source.
local function batches_of(camera, ...)
  local meshes = { ... }
  local batches = Fixture.scene(camera, function()
    for _, mesh in ipairs(meshes) do Poly3D.draw(mesh, {}) end
  end)
  local by_source = { count = #batches }
  for _, batch in ipairs(batches) do by_source[batch.source] = batch end
  return by_source
end

-- A hut seen from the front: a wall of `road`, a gable of `tree`, a door of
-- sprite 6, and a flat step. At a distance of 10, one unit is 16 pixels.
local function hut()
  return {
    points = {
      { -4, 2, 10 }, { 4, 2, 10 }, { 4, -2, 10 }, { -4, -2, 10 }, { 0, 5, 10 },
      { -1, 0, 9 }, { 1, 0, 9 }, { 1, -2, 9 }, { -1, -2, 9 },
      { -1, -2, 8 }, { 1, -2, 8 },
    },
    faces = {
      { 1, 2, 3, 4, picture = "road", uv = { 0, 0, 2, 0, 2, 1, 0, 1 } },
      { 1, 5, 2, picture = "tree", uv = { 0, 1, 0.5, 0, 1, 1 }, color = gfx.COLOR_PINK },
      { 6, 7, 8, 9, picture = 6 },
      { 9, 8, 11, 10, color = gfx.COLOR_BROWN },
    },
  }
end

tests["the faces of one mesh have different pictures, or only a color"] = function()
  local batches = batches_of({}, hut())
  Expect.equal(batches.count, 4, "batches")
  Expect.equal(#batches.road, 2, "triangles of the wall")
  Expect.equal(#batches.tree, 1, "of the gable")
  Expect.equal(#batches.sheet, 2, "of the door")
  Expect.equal(#batches.flat, 2, "of the step")
  Expect.equal(batches.road[1].color, gfx.COLOR_TRUE_WHITE, "the wall's tint")
  Expect.equal(batches.tree[1].color, gfx.COLOR_PINK, "the gable's tint")
end

tests["each corner has the part of the picture that its uv says"] = function()
  local batches = batches_of({}, hut())
  -- The wall is 128 by 64 pixels on screen, and shows the 64x32 road twice.
  expect_texture(batches.road, 160 - 64, 90 - 32, 0, 0)
  expect_texture(batches.road, 160, 90, 64, 16)
  -- The 16x32 tree, from the gable's foot at y = 2 to its top at y = 5.
  expect_texture(batches.tree, 160, 90 - 32, 8, 32)
  expect_texture(batches.tree, 160, 90 - 56, 8, 16)
end

tests["two huts share the batches of their pictures"] = function()
  local batches = batches_of({}, hut(), hut())
  Expect.equal(batches.count, 4, "batches")
  Expect.equal(#batches.road, 4, "triangles of the walls")
end

tests["four corners without uv show the whole picture once"] = function()
  local door = batches_of({}, hut()).sheet
  local low_u, high_u = Fixture.range(door, "u")
  local low_v, high_v = Fixture.range(door, "v")
  -- Sprite 6 is the second one of the second row.
  Expect.equal(("%g %g %g %g"):format(low_u, high_u, low_v, high_v), "16 32 16 32")
  -- Its first corner is at the picture's top left.
  expect_texture(door, 160 - 160 / 9, 90, 16, 16)
end

-- A wall 4 high along the right of the way ahead, 3 beside the viewer, from
-- far behind to far ahead. It shows the road once for every 8 units of length.
local SIDE_WALL = {
  points = { { 3, 2, 80 }, { 3, 2, -80 }, { 3, -2, -80 }, { 3, -2, 80 } },
  faces = { { 1, 2, 3, 4, picture = "road", uv = { 0, 0, 20, 0, 20, 1, 0, 1 } } },
}

tests["a wall that runs past the viewer keeps its picture in place where it's cut"] = function()
  for _, camera in ipairs({
    {}, { yaw = 0.4 }, { yaw = 1.2, z = 5 }, { x = 1.5, y = 1, z = -20, yaw = 0.7, pitch = 0.2, roll = 0.3 },
  }) do
    local wall = drawn(SIDE_WALL, {}, camera)
    local nearest = Fixture.range(wall, "distance")
    Expect.equal(nearest, 1, "the nearest corner")
    -- A line of the wall's own points: to_screen says where each one shows.
    for z = -78, 78, 4 do
      local x, y = Poly3D.to_screen(camera, 3, 0.5, z)
      if x and y and x > 0 and x < 320 and y > 0 and y < 180 then
        expect_texture(wall, x, y, (80 - z) / 8 * 64, 1.5 / 4 * 32)
      end
    end
  end
end

tests["a box takes pictures in place of colors"] = function()
  local box = Poly3D.box(2, 4, 2, { picture = "road" }, { picture = 6, color = gfx.COLOR_PINK }, gfx.COLOR_RED)
  local front = drawn(box, {}, { z = -11 })
  Expect.equal(front.source, "road", "the front's source")
  expect_texture(front, 160, 90, 32, 16)
  expect_texture(front, 144 + 8, 58 + 16, 16, 8)
  Expect.equal(drawn(box, {}, { y = 12, pitch = -math.pi / 2 })[1].color, gfx.COLOR_RED, "the top")
  Expect.equal(drawn(box, {}, { x = 11, yaw = -math.pi / 2 })[1].color, gfx.COLOR_PINK, "the side's tint")
  Fixture.expect_plain_data(box)
end

tests["every side of a box shows its picture upright, and not mirrored"] = function()
  local box = Poly3D.box(2, 2, 2, { picture = "road" })
  local right = math.pi / 2
  for name, camera in pairs({
    front = { z = -11 }, back = { z = 11, yaw = 2 * right }, left = { x = -11, yaw = right }, right = { x = 11, yaw = -right },
    top = { y = 11, pitch = -right },
  }) do
    local side = drawn(box, {}, camera)
    local u, v = Fixture.texture_at(side, 160 - 8, 90 - 8)
    Expect.near(u, 16, "u at the top left of the " .. name)
    Expect.near(v, 8, "v at the top left of the " .. name)
  end
end

tests["a box's uv repeats its picture"] = function()
  local box = Poly3D.box(2, 2, 2, { picture = "road", uv = { 0, 0, 3, 0, 3, 2, 0, 2 } })
  expect_texture(drawn(box, {}, { z = -11 }), 160, 90, 1.5 * 64, 32)
end

tests["a wall stands on its place, and shows its picture once"] = function()
  local wall = drawn(Poly3D.wall(8, 4, { picture = "road" }), {}, { z = -10 })
  Expect.equal(#wall, 2, "triangles")
  expect_texture(wall, 160 - 64 + 1, 90 - 64 + 1, 0.5, 0.5)
  expect_texture(wall, 160, 90 - 32, 32, 16)
  Expect.equal(select(2, Fixture.range(wall, "y")), 90, "its foot")
  Fixture.expect_plain_data(Poly3D.wall(8, 4, { picture = "road" }))
end

tests["a wall repeats its picture from its top left"] = function()
  local wall = drawn(Poly3D.wall(8, 4, { picture = "road" }, 4, 2), {}, { z = -10 })
  expect_texture(wall, 160, 90 - 32, 64, 32)
  local square = drawn(Poly3D.wall(8, 4, { picture = "road" }, 2), {}, { z = -10 })
  expect_texture(square, 160, 90 - 32, 2 * 64, 32)
end

tests["a wall takes what a side of a box takes: a color, or a picture with a tint and a uv"] = function()
  local plain = drawn(Poly3D.wall(8, 4, gfx.COLOR_GREEN), {}, { z = -10 })
  Expect.equal(plain.source .. " " .. plain[1].color, "flat " .. gfx.COLOR_GREEN)
  local half = drawn(Poly3D.wall(8, 4, { picture = "road", color = gfx.COLOR_PINK, uv = { 0, 0, 0.5, 0, 0.5, 1, 0, 1 } }), {}, { z = -10 })
  Expect.equal(half[1].color, gfx.COLOR_PINK, "the tint")
  expect_texture(half, 160, 90 - 32, 16, 16)
end

tests["a wall isn't seen from behind"] = function()
  Expect.equal(#drawn(Poly3D.wall(8, 4, { picture = "road" }), {}, { z = 10, yaw = math.pi }), 0, "triangles")
end

return tests

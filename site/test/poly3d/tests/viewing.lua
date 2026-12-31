-- Where the points of a scene land on screen.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local RIGHT_ANGLE = math.pi / 2

local tests = {}

local function expect_at(camera, point, wanted_x, wanted_y, wanted_distance)
  local x, y, distance = Poly3D.to_screen(camera, point[1], point[2], point[3])
  Expect.near(x, wanted_x, "x")
  Expect.near(y, wanted_y, "y")
  Expect.near(distance, wanted_distance, "distance")
end

tests["a point straight ahead is in the middle of the screen"] = function()
  expect_at({}, { 0, 0, 10 }, 160, 90, 10)
  expect_at({ x = 3, y = 4, z = -5 }, { 3, 4, 5 }, 160, 90, 10)
end

tests["x goes right, y goes up, and twice as far is half as far from the middle"] = function()
  expect_at({}, { 2, 1, 10 }, 192, 74, 10)
  expect_at({}, { 2, 1, 20 }, 176, 82, 20)
end

tests["the 3D camera turns to the right, looks up and leans"] = function()
  expect_at({ yaw = RIGHT_ANGLE }, { 10, 0, 0 }, 160, 90, 10)
  expect_at({ pitch = RIGHT_ANGLE }, { 0, 10, 0 }, 160, 90, 10)
  -- Leaning to the right, what is above is to the left.
  expect_at({ roll = RIGHT_ANGLE }, { 0, 1, 10 }, 144, 90, 10)
end

tests["a turned and moved 3D camera sees what is in front of its nose"] = function()
  local camera = { x = 1, y = 2, z = 3, pitch = 0.4, yaw = 2.5, roll = -0.7 }
  local x, y, z = Poly3D.apply(Poly3D.place(camera), 0, 0, 12)
  expect_at(camera, { x, y, z }, 160, 90, 12)
end

tests["zoom is the pixels of one unit at a distance of 1"] = function()
  expect_at({ zoom = 300 }, { 1, 0, 10 }, 190, 90, 10)
end

tests["a horizon of its own moves the whole picture up, and keeps upright walls upright"] = function()
  expect_at({ horizon = 72 }, { 0, 0, 10 }, 160, 72, 10)
  expect_at({ horizon = 72 }, { 2, 1, 10 }, 192, 56, 10)
  local camera = { y = 3, yaw = 0.4, zoom = 200, horizon = 72 }
  local wall = Fixture.drawn(Poly3D.wall(4, 6, 9), { x = 3, z = 12 }, camera)[1]
  Expect.near(wall[2].x, wall[3].x, "the foot of the wall's right side")
  local x, y = Poly3D.to_screen(camera, 5, 0, 12)
  Expect.near(wall[3].x, x, "x")
  Expect.near(wall[3].y, y, "y")
end

tests["a face cut at the viewer and a billboard follow the horizon"] = function()
  local floor, place = Poly3D.floor(4, 40, 9), { y = -2 }
  local _, in_the_middle = Fixture.range(Fixture.drawn(floor, place), "y")
  local _, raised = Fixture.range(Fixture.drawn(floor, place, { horizon = 72 }), "y")
  Expect.near(raised, in_the_middle - 18, "the floor's near edge")
  local tree = Fixture.scene({ horizon = 72 }, function() Poly3D.billboard("tree", { z = 10 }, 2) end)[1]
  Expect.near(select(2, Fixture.range(tree, "y")), 72, "the billboard's foot")
end

tests["what is behind the viewer, or nearer than 1, is nowhere on screen"] = function()
  Expect.equal(Poly3D.to_screen({}, 0, 0, -10), nil, "behind")
  Expect.equal(Poly3D.to_screen({}, 0, 0, 0), nil, "at the viewer")
  Expect.equal(Poly3D.to_screen({}, 0, 0, 0.9), nil, "too near")
  Expect.near(select(3, Poly3D.to_screen({}, 0, 0, 1)), 1, "the nearest")
end

tests["a mesh lands where to_screen says"] = function()
  local camera = { x = 1, y = 3, z = -4, pitch = -0.2, yaw = 0.3, roll = 0.1 }
  local mesh = { points = { { 0, 0, 6 }, { 1, 2, 6 }, { 2, 0, 7 } }, faces = { { 1, 2, 3, color = 9 } } }
  local triangle = Fixture.drawn(mesh, {}, camera)[1]
  for i, point in ipairs(mesh.points) do
    expect_at(camera, point, triangle[i].x, triangle[i].y, triangle[i].distance)
  end
end

return tests

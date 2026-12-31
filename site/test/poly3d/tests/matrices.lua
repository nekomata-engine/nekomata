-- The matrices, used without the rest of the library.

local Expect = require("expect")
local Poly3D = require("poly3d")

local RIGHT_ANGLE = math.pi / 2

local tests = {}

local function expect_point(matrix, point, wanted)
  local x, y, z = Poly3D.apply(matrix, point[1], point[2], point[3])
  Expect.near(x, wanted[1], "x")
  Expect.near(y, wanted[2], "y")
  Expect.near(z, wanted[3], "z")
end

tests["a move adds to a point"] = function()
  expect_point(Poly3D.move(10, 20, 30), { 1, 2, 3 }, { 11, 22, 33 })
end

tests["a scale multiplies a point, by one number or by three"] = function()
  expect_point(Poly3D.scale(2), { 1, 2, 3 }, { 2, 4, 6 })
  expect_point(Poly3D.scale(2, 3, 4), { 1, 2, 3 }, { 2, 6, 12 })
end

tests["pitch lifts the nose, yaw turns it to the right, roll drops the right wing"] = function()
  local nose, wing = { 0, 0, 1 }, { 1, 0, 0 }
  expect_point(Poly3D.turn(RIGHT_ANGLE, 0, 0), nose, { 0, 1, 0 })
  expect_point(Poly3D.turn(0, RIGHT_ANGLE, 0), nose, { 1, 0, 0 })
  expect_point(Poly3D.turn(0, 0, RIGHT_ANGLE), wing, { 0, -1, 0 })
end

tests["roll comes first, then pitch, then yaw"] = function()
  local all = Poly3D.turn(0.3, 0.5, 0.7)
  local one_by_one = Poly3D.combine(Poly3D.combine(Poly3D.turn(0, 0, 0.7), Poly3D.turn(0.3, 0, 0)), Poly3D.turn(0, 0.5, 0))
  local x, y, z = Poly3D.apply(one_by_one, 1, 2, 3)
  expect_point(all, { 1, 2, 3 }, { x, y, z })
end

tests["combined matrices do what they do one after the other"] = function()
  local move, turn = Poly3D.move(0, 0, 5), Poly3D.turn(0, RIGHT_ANGLE, 0)
  expect_point(Poly3D.combine(move, turn), { 0, 0, 0 }, { 5, 0, 0 })
  expect_point(Poly3D.combine(turn, move), { 0, 0, 0 }, { 0, 0, 5 })

  local first, second = Poly3D.turn(0.4, 1.1, -0.6), Poly3D.combine(Poly3D.scale(2, 3, 4), Poly3D.move(7, 8, 9))
  local x, y, z = Poly3D.apply(second, Poly3D.apply(first, 1, 2, 3))
  expect_point(Poly3D.combine(first, second), { 1, 2, 3 }, { x, y, z })
end

tests["perspective gives the place on screen times the distance, and the distance"] = function()
  local x, y, distance = Poly3D.apply(Poly3D.perspective(100, 160, 90), 2, 1, 10)
  Expect.near(distance, 10, "distance")
  Expect.near(x / distance, 180, "x")
  Expect.near(y / distance, 80, "y")
end

tests["a matrix can go into a table that is there already"] = function()
  local kept = {}
  Expect.equal(Poly3D.move(1, 2, 3, kept), kept, "a move")
  Expect.equal(Poly3D.combine(kept, Poly3D.scale(2), kept), kept, "one of the two matrices")
  expect_point(kept, { 0, 0, 0 }, { 2, 4, 6 })
end

tests["a place is scaled, turned, then moved"] = function()
  local place = { x = 10, y = 20, z = 30, yaw = RIGHT_ANGLE, scale = 2 }
  expect_point(Poly3D.place(place), { 0, 0, 1 }, { 12, 20, 30 })
  expect_point(Poly3D.place({}), { 1, 2, 3 }, { 1, 2, 3 })
end

return tests

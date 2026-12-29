-- Faces that reach behind the near distance, which is 1.

local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

-- A floor 1 below the viewer, 200 wide, from z = `near` to z = 50.
local function floor_from(near)
  return {
    points = { { -100, -1, 50 }, { 100, -1, 50 }, { 100, -1, near }, { -100, -1, near } },
    faces = { { 1, 2, 3, 4, color = gfx.COLOR_GREEN } },
  }
end

tests["a floor that runs under the viewer is cut at the near distance"] = function()
  local triangles = Fixture.drawn(floor_from(-50), {})
  Expect.equal(#triangles, 2, "triangles")
  local nearest, farthest = Fixture.range(triangles, "distance")
  Expect.equal(nearest, 1, "the nearest corner")
  Expect.near(farthest, 50, "the farthest")
  -- At a distance of 1, one unit is 160 pixels.
  local left, right = Fixture.range(triangles, "x")
  Expect.near(left, 160 - 100 * 160, "left")
  Expect.near(right, 160 + 100 * 160, "right")
  local far_edge, near_edge = Fixture.range(triangles, "y")
  Expect.near(far_edge, 90 + 160 / 50, "the far edge")
  Expect.near(near_edge, 90 + 160, "the near edge")
end

tests["a cut keeps each corner on its own side"] = function()
  Fixture.each_corner(Fixture.drawn(floor_from(-50), { yaw = 0.8, roll = 0.2 }), function(corner)
    Expect.equal(corner.distance >= 1, true, "a corner at " .. corner.distance .. " is far enough")
  end)
end

-- One point behind the viewer at the right, the others 10 ahead.
local LEAF = {
  points = { { -5, 0, 10 }, { 0, 5, 10 }, { 5, 0, -10 }, { 0, -5, 10 } },
  faces = { { 1, 2, 3, 4, color = gfx.COLOR_GREEN } },
}

tests["with one of four corners cut off, five are left"] = function()
  Expect.equal(#Fixture.drawn(LEAF, {}), 3, "triangles")
end

tests["a triangle keeps one or two of its corners"] = function()
  local mesh = { points = { { 0, 0, 10 }, { 5, 0, -10 }, { -5, -5, -10 } }, faces = { { 1, 2, 3, color = 9 } }, both_sides = true }
  Expect.equal(#Fixture.drawn(mesh, {}), 1, "with one in front")
  mesh.points[2][3] = 10
  Expect.equal(#Fixture.drawn(mesh, {}), 2, "with two in front")
end

tests["a cut face is still left out from behind and outside the view"] = function()
  Expect.equal(#Fixture.drawn(floor_from(-50), {}, { y = -2 }), 0, "from below")
  Expect.equal(#Fixture.drawn(floor_from(-50), {}, { pitch = 1.4, y = 5 }), 0, "looking up")
end

return tests

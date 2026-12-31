-- Which triangles a scene comes down to.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local BLACK, RED, BLUE, WHITE = gfx.COLOR_BLACK, gfx.COLOR_RED, gfx.COLOR_BLUE, gfx.COLOR_WHITE

local tests = {}

local function colors(triangles)
  local list = {}
  for i, triangle in ipairs(triangles) do list[i] = triangle.color end
  table.sort(list)
  return table.concat(list, " ")
end

local function colored(...) return table.concat({ ... }, " ") end

tests["a box seen from the front gives only its front"] = function()
  local triangles = Fixture.drawn(Poly3D.box(2, 4, 2, RED, BLUE, WHITE), { z = 11 })
  Expect.equal(colors(triangles), colored(RED, RED))
  -- The front is 2 by 4, at a distance of 10.
  local low_x, high_x = Fixture.range(triangles, "x")
  local low_y, high_y = Fixture.range(triangles, "y")
  Expect.near(low_x, 144, "left")
  Expect.near(high_x, 176, "right")
  Expect.near(low_y, 58, "top")
  Expect.near(high_y, 122, "bottom")
end

tests["a box shows the sides that face the viewer"] = function()
  local box = Poly3D.box(2, 2, 2, RED, BLUE, WHITE)
  Expect.equal(colors(Fixture.drawn(box, { x = -5, y = -3, z = 10 })), colored(WHITE, WHITE, RED, RED, BLUE, BLUE))
  Expect.equal(colors(Fixture.drawn(box, { x = 5, z = 10 })), colored(RED, RED, BLUE, BLUE))
  Expect.equal(colors(Fixture.drawn(box, { z = 10, yaw = math.pi / 2 })), colored(BLUE, BLUE))
end

tests["each face of a box is seen from its own side, and no other"] = function()
  local box = Poly3D.box(2, 2, 2, 0)
  for i, face in ipairs(box.faces) do face.color = i end
  local half, right = math.pi, math.pi / 2
  local from = {
    { z = -10 }, { z = 10, yaw = half }, { x = -10, yaw = right }, { x = 10, yaw = -right },
    { y = 10, pitch = -right }, { y = -10, pitch = right },
  }
  for i, camera in ipairs(from) do
    Expect.equal(colors(Fixture.drawn(box, {}, camera)), colored(i, i), "from side " .. i)
  end
end

tests["a face is drawn from behind only if the mesh says both sides show"] = function()
  local mesh = { points = { { -1, 0, 0 }, { 0, 1, 0 }, { 1, 0, 0 } }, faces = { { 1, 2, 3, color = RED } } }
  Expect.equal(#Fixture.drawn(mesh, { z = 5 }), 1, "from the front")
  Expect.equal(#Fixture.drawn(mesh, { z = 5, yaw = math.pi }), 0, "from behind")
  mesh.both_sides = true
  Expect.equal(#Fixture.drawn(mesh, { z = 5, yaw = math.pi }), 1, "from behind, with both sides")
end

tests["a mirrored mesh shows the sides that face the viewer, also where it's cut"] = function()
  local box = Poly3D.box(2, 2, 2, RED, BLUE, WHITE)
  Expect.equal(colors(Fixture.drawn(box, { x = -5, y = -3, z = 10, scale = -1 })), colored(WHITE, WHITE, RED, RED, BLUE, BLUE))
  local front = Fixture.drawn(box, Poly3D.combine(Poly3D.scale(-1, 1, 1), Poly3D.move(0, 0, 11)))
  Expect.near(front[1][1].distance, 10, "the distance of the front, mirrored by a matrix")
  Expect.equal(#Fixture.drawn(box, Poly3D.combine(Poly3D.scale(-1, -1, 1), Poly3D.move(0, 0, 11))), 2, "triangles, mirrored twice")

  local floor = Poly3D.floor(200, 200, RED)
  local mirrored = Poly3D.scale(-1, 1, 1)
  Expect.equal(#Fixture.drawn(floor, mirrored, { y = 1 }), #Fixture.drawn(floor, {}, { y = 1 }), "triangles of a cut floor")
  Expect.equal(#Fixture.drawn(floor, mirrored, { y = -1 }), 0, "triangles of a cut floor from below")
end

tests["what is behind the viewer or outside the view gives nothing"] = function()
  local box = Poly3D.box(2, 2, 2, RED)
  for name, place in pairs({
    behind = { z = -10 }, left = { x = -13, z = 10 }, right = { x = 13, z = 10 }, above = { y = 9, z = 10 }, below = { y = -9, z = 10 },
  }) do
    local batches = Fixture.record(function()
      Poly3D.begin({})
      Poly3D.draw(box, place)
      Expect.equal(Poly3D.finish(), 0, name)
    end)
    Expect.equal(#batches, 0, "batches of a box " .. name)
  end
  Expect.equal(#Fixture.drawn(box, { x = 10, z = 11 }) > 0, true, "at the edge of the view")
end

tests["one that covers the whole view is drawn, though all its corners are outside"] = function()
  Expect.equal(#Fixture.drawn(Poly3D.box(100, 100, 2, RED), { z = 5 }), 2)
end

tests["the view moves with gfx.camera"] = function()
  local place = { x = 13, z = 10 }
  gfx.camera(100, 0)
  local shown = #Fixture.drawn(Poly3D.box(2, 2, 2, RED), place)
  local x = gfx.camera()
  Expect.equal(shown > 0, true, "what the moved view shows")
  Expect.equal(x, 100, "the game's own gfx.camera")
  Expect.equal(#Fixture.drawn(Poly3D.box(2, 2, 2, RED), place), 0, "triangles once it's back")
end

tests["one mesh is drawn at many places, in one batch"] = function()
  local box = Poly3D.box(2, 2, 2, RED)
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(box, { z = 11 })
    Poly3D.draw(box, { z = 21 })
    Poly3D.draw(box, Poly3D.move(0, 0, 41))
    Expect.equal(Poly3D.finish(), 6, "the count")
  end)
  Expect.equal(#batches, 1, "batches")
  Expect.near(batches[1][1][1].distance, 10, "the first")
  Expect.near(batches[1][3][1].distance, 20, "the second")
  Expect.near(batches[1][5][1].distance, 40, "the third, placed by a matrix")
end

tests["a color given to draw replaces the mesh's own"] = function()
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(Poly3D.box(2, 2, 2, RED), { z = 11 }, BLACK)
    Poly3D.finish()
  end)
  Expect.equal(colors(batches[1]), colored(BLACK, BLACK))
end

tests["the batch gets the fog, and none without it"] = function()
  local fog = { color = BLUE, from = 10, to = 40 }
  local box = Poly3D.box(2, 2, 2, RED)
  local batches = Fixture.record(function()
    Poly3D.begin({}, fog)
    Poly3D.draw(box, { z = 10 })
    Poly3D.finish()
  end)
  Expect.equal(batches[1].options.fog.to, 40, "the end of the fog")
  local again = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(box, { z = 10 })
    Poly3D.finish()
  end)
  Expect.equal(again[1].options.fog, nil, "the fog of the next scene")
end

return tests

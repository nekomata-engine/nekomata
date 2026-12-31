-- What is drawn with an alpha: after the solid things, in the order of the game.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local tests = {}

local BOX = Poly3D.box(2, 2, 2, gfx.COLOR_RED)
local ROAD = Poly3D.floor(8, 8, { picture = "road" })
local BELOW, AHEAD, NEARER = { y = -2, z = 20 }, { z = 20 }, { z = 10 }

-- What each batch draws, with its alpha, such as "road 1".
local function summary(batches)
  local list = {}
  for _, batch in ipairs(batches) do table.insert(list, ("%s %g"):format(batch.source, batch.options.alpha or 1)) end
  return table.concat(list, ", ")
end

tests["what is see-through comes after everything solid"] = function()
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(BOX, NEARER, nil, 0.5)
    Poly3D.draw(BOX, AHEAD)
    Poly3D.billboard("tree", AHEAD, 2, nil, false, 0.25)
    Poly3D.draw(ROAD, BELOW)
    Expect.equal(Poly3D.finish(), 8, "the count of all batches")
  end)
  Expect.equal(summary(batches), "flat 1, road 1, flat 0.5, tree 0.25")
end

tests["see-through things keep the order they were drawn in"] = function()
  local batches = Fixture.scene({}, function()
    Poly3D.draw(BOX, AHEAD, nil, 0.5)
    Poly3D.draw(ROAD, BELOW, nil, 0.5)
    Poly3D.draw(BOX, NEARER, nil, 0.5)
    Poly3D.draw(BOX, NEARER, nil, 0.5)
    Poly3D.draw(BOX, NEARER, nil, 0.75)
  end)
  Expect.equal(summary(batches), "flat 0.5, road 0.5, flat 0.5, flat 0.75")
  Expect.equal(#batches[3], 4, "the triangles of two boxes in a row")
end

tests["a see-through mesh is where the solid one is, with its colors"] = function()
  local solid = Fixture.scene({}, function() Poly3D.draw(BOX, AHEAD, gfx.COLOR_BLUE) end)[1]
  local see_through = Fixture.scene({}, function() Poly3D.draw(BOX, AHEAD, gfx.COLOR_BLUE, 0.5) end)[1]
  Expect.equal(table.concat(see_through.raw, " "), table.concat(solid.raw, " "))
end

tests["an alpha of 1 is solid, and one of 0 draws nothing"] = function()
  local batches = Fixture.scene({}, function()
    Poly3D.draw(BOX, AHEAD, nil, 0)
    Poly3D.billboard("tree", AHEAD, 2, nil, false, 0)
    Poly3D.draw(BOX, AHEAD, nil, 1)
    Poly3D.draw(BOX, AHEAD)
  end)
  Expect.equal(summary(batches), "flat 1")
  Expect.equal(batches[1].options.alpha, nil, "the alpha of the solid batch")
end

tests["something that fades uses the same table in every frame"] = function()
  local tables, count = {}, 0
  for step = 1, 20 do
    local batch = Fixture.scene({}, function() Poly3D.draw(BOX, AHEAD, nil, step / 21) end)[1]
    Expect.near(batch.options.alpha, step / 21, "the alpha")
    if not tables[batch.raw] then tables[batch.raw], count = true, count + 1 end
  end
  Expect.equal(count, 1, "the number of tables")
end

tests["a see-through batch gets the fog, and a repeated sprite its cell"] = function()
  local floor = Poly3D.floor(8, 8, { picture = 6 }, 2)
  local batch = Fixture.record(function()
    Poly3D.begin({}, { color = gfx.COLOR_BLUE, from = 10, to = 40 })
    Poly3D.draw(floor, BELOW, nil, 0.5)
    Poly3D.finish()
  end)[1]
  Expect.equal(batch.options.fog.to, 40, "the end of the fog")
  Expect.equal(("%g %g"):format(batch.options.rect.x, batch.options.rect.y), "16 16", "sprite 6")
end

tests["a mesh can change between two draws of a frame"] = function()
  local wall = Poly3D.wall(2, 2, { picture = "road" })
  local face = wall.faces[1]
  local batch = Fixture.scene({}, function()
    face.color = gfx.COLOR_RED
    Poly3D.draw(wall, AHEAD)
    face.color, face.uv = gfx.COLOR_BLUE, { 0.5, 0, 1.5, 0, 1.5, 1, 0.5, 1 }
    wall.points[1][1] = -2
    Poly3D.draw(wall, AHEAD)
  end)[1]
  Expect.equal(batch[1].color .. " " .. batch[3].color, gfx.COLOR_RED .. " " .. gfx.COLOR_BLUE, "the colors")
  Expect.near(batch[1][1].u, 0, "the first corner's u")
  Expect.near(batch[3][1].u, 32, "the first corner's u in the second draw")
  Expect.near(batch[3][1].x - batch[1][1].x, -8, "the step to the left")
end

return tests

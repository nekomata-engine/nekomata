-- One batch for each texture, whatever order the scene is drawn in.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local tests = {}

-- What a batch draws, and with how many triangles, such as "road 2".
local function summary(batches)
  local list = {}
  for _, batch in ipairs(batches) do table.insert(list, batch.source .. " " .. #batch) end
  return table.concat(list, ", ")
end

local BOX = Poly3D.box(2, 2, 2, gfx.COLOR_RED)
local BELOW, AHEAD = { y = -2, z = 20 }, { z = 20 }

tests["what has one texture comes in one batch, and with two textures in two"] = function()
  local road, wide_road, tree = Poly3D.floor(8, 8, { picture = "road" }), Poly3D.floor(20, 8, { picture = "road" }, 2), Poly3D.floor(8, 8, { picture = "tree" })
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(road, BELOW)
    Poly3D.draw(BOX, AHEAD)
    Poly3D.draw(tree, BELOW)
    Poly3D.draw(wide_road, BELOW)
    Poly3D.billboard("tree", AHEAD, 2)
    Poly3D.draw(BOX, AHEAD)
    Expect.equal(Poly3D.finish(), 12, "the count of all batches")
  end)
  Expect.equal(summary(batches), "road 4, flat 4, tree 4")
end

tests["billboards of many sprites share one batch, and a repeated sprite has its own"] = function()
  local floor = Poly3D.floor(8, 8, { picture = 1 }, 2)
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(floor, BELOW)
    for sprite = 1, 8 do Poly3D.billboard(sprite, AHEAD, 2) end
    Poly3D.draw(floor, BELOW)
    Poly3D.finish()
  end)
  Expect.equal(summary(batches), "cell 4, sheet 16")
end

tests["faces that show a sprite once share the billboards' batch"] = function()
  local crate, chest = Poly3D.box(2, 2, 2, { picture = 7 }), Poly3D.box(2, 2, 2, { picture = 2 })
  local half = Poly3D.wall(2, 2, { picture = 6, uv = { 0.5, 0, 1, 0, 1, 0.5, 0.5, 0.5 } })
  local batches = Fixture.scene({}, function()
    Poly3D.draw(crate, { z = 11 })
    Poly3D.draw(chest, AHEAD)
    Poly3D.billboard(5, AHEAD, 2)
    Poly3D.draw(half, { y = 3, z = 10 })
  end)
  Expect.equal(summary(batches), "sheet 8")
  -- Sprite 7 is the third one of the second row, and 6 is before it.
  Fixture.expect_texture({ batches[1][1], batches[1][2] }, 160, 90, 32 + 8, 16 + 8)
  Fixture.expect_texture({ batches[1][7], batches[1][8] }, 160, 90 - 64, 16 + 12, 16 + 4)
end

tests["a face that shows a sprite once keeps its cell where it's cut"] = function()
  -- It goes from 10 behind the viewer to 10 ahead, at the left.
  local mesh = {
    points = { { -2, 1, -10 }, { -2, 1, 10 }, { -2, -1, 10 }, { -2, -1, -10 } },
    faces = { { 1, 2, 3, 4, picture = 7 } },
  }
  local cut = Fixture.drawn(mesh, {}, { yaw = -0.6 })
  Expect.equal(cut.source, "sheet", "the source")
  Expect.equal(Fixture.range(cut, "distance"), 1, "the nearest corner")
  local x, y = Poly3D.to_screen({ yaw = -0.6 }, -2, 0, 5)
  Fixture.expect_texture(cut, x, y, 32 + 12, 16 + 8)
end

tests["a face whose picture changes shows the new one"] = function()
  local mesh = Poly3D.wall(2, 2, { picture = 7 })
  local face, place = mesh.faces[1], { y = -1, z = 10 }
  Expect.equal(Fixture.drawn(mesh, place).source, "sheet", "sprite 7")
  face.picture = 6
  local options = Fixture.drawn(mesh, place).options
  Expect.equal(("%g %g"):format(options.rect.x, options.rect.y), "16 16", "sprite 6")
  face.picture = "road"
  Expect.equal(Fixture.drawn(mesh, place).source, "road", "the image")
  face.picture, face.color = nil, gfx.COLOR_RED
  Expect.equal(Fixture.drawn(mesh, place).source, "flat", "the color")
  mesh.faces[2] = { 4, 3, 2, 1, picture = 7 }
  Expect.equal(Fixture.drawn(mesh, { y = -1, z = 10, yaw = math.pi }).source, "cell", "the added face")
end

tests["another number of columns takes effect"] = function()
  local floor, wall = Poly3D.floor(8, 8, { picture = 6 }, 2), Poly3D.wall(2, 2, { picture = 7 })
  local function cells()
    local batches = Fixture.scene({}, function()
      Poly3D.draw(floor, BELOW)
      Poly3D.draw(wall, { y = -1, z = 10 })
    end)
    local rect = batches[1].options.rect
    return ("%g %g, %g %g"):format(rect.x, rect.y, (Fixture.range(batches[2], "u")), (Fixture.range(batches[2], "v")))
  end
  Expect.equal(cells(), "16 16, 32 16", "with 4 columns")
  Poly3D.set_sheet_columns(2)
  local with_2 = cells()
  Poly3D.set_sheet_columns(4)
  Expect.equal(with_2, "16 32, 0 48", "with 2 columns")
end

tests["each batch gets the fog"] = function()
  local fog = { color = gfx.COLOR_BLUE, from = 10, to = 40 }
  local batches = Fixture.record(function()
    Poly3D.begin({}, fog)
    Poly3D.draw(BOX, AHEAD)
    Poly3D.billboard("tree", AHEAD, 2)
    Poly3D.finish()
  end)
  Expect.equal(batches[1].options.fog.to, 40, "the end of the first's")
  Expect.equal(batches[2].options.fog.to, 40, "the end of the second's")
end

tests["a texture that the next frame doesn't use leaves nothing behind"] = function()
  local function frame(trees, boxes)
    return Fixture.record(function()
      Poly3D.begin({})
      for _ = 1, trees do Poly3D.billboard("tree", AHEAD, 2) end
      for _ = 1, boxes do Poly3D.draw(BOX, AHEAD) end
      Expect.equal(Poly3D.finish(), (trees + boxes) * 2, "the count")
    end)
  end
  local first = frame(3, 1)
  Expect.equal(summary(first), "tree 6, flat 2")
  Expect.equal(summary(frame(0, 2)), "flat 4")
  local third = frame(1, 1)
  Expect.equal(summary(third), "tree 2, flat 2")
  Expect.equal(third[1].raw, first[1].raw, "the table")
end

return tests

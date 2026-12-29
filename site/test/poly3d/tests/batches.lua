-- One batch for each texture, whatever order the scene is drawn in.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local tests = {}

-- What a batch draws, and with how many triangles, such as "road 2".
local function summary(batches)
  local list = {}
  for _, batch in ipairs(batches) do
    local options = batch.options
    local source = options.image or options.rect and "cell" or options.sheet and "sheet" or "flat"
    table.insert(list, source .. " " .. #batch)
  end
  return table.concat(list, ", ")
end

local BOX = Poly3D.box(2, 2, 2, gfx.COLOR_RED)
local BELOW, AHEAD = { y = -2, z = 20 }, { z = 20 }

tests["what has one texture comes in one batch, and with two textures in two"] = function()
  local road, wide_road, tree = Poly3D.floor(8, 8, "road"), Poly3D.floor(20, 8, "road", 2), Poly3D.floor(8, 8, "tree")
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
  local floor = Poly3D.floor(8, 8, 1, 2)
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(floor, BELOW)
    for sprite = 1, 8 do Poly3D.billboard(sprite, AHEAD, 2) end
    Poly3D.draw(floor, BELOW)
    Poly3D.finish()
  end)
  Expect.equal(summary(batches), "cell 4, sheet 16")
end

tests["each batch gets the fog"] = function()
  local fog = { color = gfx.COLOR_BLUE, from = 10, to = 40 }
  local batches = Fixture.record(function()
    Poly3D.begin({}, fog)
    Poly3D.draw(BOX, AHEAD)
    Poly3D.billboard("tree", AHEAD, 2)
    Poly3D.finish()
  end)
  Expect.equal(batches[1].options.fog, fog, "the first")
  Expect.equal(batches[2].options.fog, fog, "the second")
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

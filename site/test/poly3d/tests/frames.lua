-- What stays from one frame to the next, and through a live reload.

local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

local function boxes(Poly3D, count)
  local box = Poly3D.box(2, 2, 2, gfx.COLOR_RED)
  return Fixture.record(function()
    Poly3D.begin({})
    for i = 1, count do Poly3D.draw(box, { z = 10 * i }) end
    Poly3D.finish()
  end)[1]
end

tests["the engine's table is used again, and holds no more than the frame draws"] = function()
  local Poly3D = require("poly3d")
  local many, few, more = boxes(Poly3D, 5), boxes(Poly3D, 2), boxes(Poly3D, 6)
  Expect.equal(#many, 10, "five boxes")
  Expect.equal(#few, 4, "then two")
  Expect.equal(#more, 12, "then six")
  Expect.equal(many.raw, more.raw, "the table")
end

tests["drawing makes no garbage"] = function()
  local Poly3D = require("poly3d")
  local box, camera, place = Poly3D.box(2, 2, 2, gfx.COLOR_RED), { y = 1 }, { x = 0, z = 1.5, yaw = 0.3 }
  local road, tiles, ahead = Poly3D.floor(90, 90, { picture = "road" }), Poly3D.floor(90, 90, { picture = 3 }, 2), { z = 20 }
  local crate, fog = Poly3D.box(2, 2, 2, { picture = 3 }), { color = 1, from = 5, to = 50 }
  local function frame()
    Poly3D.begin(camera, fog)
    Poly3D.draw(box, place) -- cut at the near distance
    place.z = 9
    Poly3D.draw(box, place)
    place.z = 1.5
    Poly3D.draw(road, ahead)
    Poly3D.draw(tiles, ahead)
    Poly3D.draw(crate, ahead)
    Poly3D.billboard("tree", ahead, 2)
    Poly3D.billboard(5, ahead, 2)
    Poly3D.finish()
  end
  -- The engine's call isn't what is measured.
  local tri_batch = gfx.tri_batch
  ---@diagnostic disable-next-line: duplicate-set-field
  gfx.tri_batch = function() end
  for _ = 1, 200 do frame() end
  collectgarbage()
  collectgarbage("stop")
  local before = collectgarbage("count")
  for _ = 1, 200 do frame() end
  local made = collectgarbage("count") - before
  collectgarbage("restart")
  gfx.tri_batch = tri_batch
  -- LuaJIT compiles while it runs, which takes some once.
  Expect.equal(made < 20, true, ("%.1f KB in 200 frames is next to nothing"):format(made))
end

tests["a frame that an error cut short leaves nothing behind"] = function()
  local Poly3D = require("poly3d")
  local batches = Fixture.record(function()
    Poly3D.begin({})
    Poly3D.draw(Poly3D.box(2, 2, 2, 9), { z = 10 })
    -- The error is here. The next frame starts over.
    Poly3D.begin({})
    Expect.equal(Poly3D.finish(), 0, "the next frame's triangles")
  end)
  Expect.equal(#batches, 0, "batches")
end

tests["a mesh and a 3D camera in State still draw after a live reload"] = function()
  local Poly3D = require("poly3d")
  State = { mesh = Poly3D.box(2, 2, 2, gfx.COLOR_RED), camera = { x = 0, y = 0, z = -11 } }
  Fixture.expect_plain_data(State)
  package.loaded["poly3d"] = nil
  local Reloaded = require("poly3d")
  package.loaded["poly3d"] = Poly3D -- the other tests go on with theirs
  Reloaded.set_sheet_columns(4) -- main.lua runs again too
  local batches = Fixture.record(function()
    Reloaded.begin(State.camera)
    Reloaded.draw(State.mesh, {})
    Reloaded.billboard(6, {}, 2)
    Reloaded.finish()
  end)
  Expect.equal(#batches[1], 2, "triangles")
  Expect.equal(#batches[2], 2, "triangles of a sprite")
end

return tests

-- What the game gets wrong is an error that says so, at the game's line.

local Expect = require("expect")
require("fixture")
local Poly3D = require("poly3d")

local tests = {}

local function expect_error(part, call)
  local passed, problem = pcall(call)
  Expect.equal(passed, false, "the call's success")
  Expect.contains(problem, part, "the error")
  Expect.contains(problem, "mistakes.lua:", "the error")
end

local function draw(mesh)
  Poly3D.begin({})
  Poly3D.draw(mesh, {})
end

tests["drawing outside begin and finish"] = function()
  Poly3D.begin({})
  Poly3D.finish()
  expect_error("call begin before draw", function() Poly3D.draw(Poly3D.box(1, 1, 1, 9), {}) end)
  expect_error("call begin before finish", function() Poly3D.finish() end)
end

tests["a scene without a 3D camera, or a mesh without a place"] = function()
  ---@diagnostic disable-next-line: missing-parameter
  expect_error("needs a 3D camera", function() Poly3D.begin() end)
  Poly3D.begin({})
  ---@diagnostic disable-next-line: missing-parameter
  expect_error("needs a place", function() Poly3D.draw(Poly3D.box(1, 1, 1, 9)) end)
end

tests["a mesh with something missing"] = function()
  local points = { { 0, 0, 5 }, { 0, 1, 5 }, { 1, 0, 5 } }
  expect_error("needs points and faces", function() draw(nil) end)
  expect_error("needs points and faces", function() draw({ points = points }) end)
  expect_error("point 1 needs three numbers", function() draw({ points = { { 1, 2 } }, faces = {} }) end)
  expect_error("face 1 has no point 4", function() draw({ points = points, faces = { { 1, 2, 4, color = 9 } } }) end)
  expect_error("face 1 needs three or four corners", function() draw({ points = points, faces = { { 1, 2, color = 9 } } }) end)
  expect_error("face 1 needs a color", function() draw({ points = points, faces = { { 1, 2, 3 } } }) end)
end

return tests

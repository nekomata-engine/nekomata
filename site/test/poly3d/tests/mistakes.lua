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

tests["a picture that can't be drawn"] = function()
  local floor = Poly3D.floor(2, 2, 3)
  ---@diagnostic disable-next-line: param-type-mismatch
  Poly3D.set_sheet_columns(nil)
  expect_error("call Poly3D.set_sheet_columns", function() draw(floor) end)
  expect_error("call Poly3D.set_sheet_columns", function() Poly3D.billboard(3, {}, 2) end)
  Poly3D.set_sheet_columns(4)
  ---@diagnostic disable-next-line: param-type-mismatch
  expect_error("a picture is a sprite's number or an image's name", function() Poly3D.billboard({}, {}, 2) end)
end

tests["a face with a picture and something wrong"] = function()
  local points = { { 0, 0, 5 }, { 0, 1, 5 }, { 1, 1, 5 }, { 1, 0, 5 } }
  local function face(corners, picture, uv)
    corners.picture, corners.uv = picture, uv
    return function() draw({ points = points, faces = { { 1, 2, 3, color = 9 }, corners } }) end
  end
  local uv_error = "face 2 needs a uv with two numbers for each corner"
  expect_error(uv_error, face({ 1, 2, 3, 4 }, "road", { 0, 0 }))
  expect_error(uv_error, face({ 1, 2, 3 }, "road", { 0, 0, 1, 0, 1, 1, 0, 1 }))
  expect_error(uv_error, face({ 1, 2, 3 }, "road")) -- only four corners can do without
  expect_error(uv_error, face({ 1, 2, 3 }, "road", { 0, 0, 1, 0, 1, "1" }))
  expect_error(uv_error, face({ 1, 2, 3 }, "road", { { 0, 0 }, { 1, 0 }, { 1, 1 } }))
  expect_error("face 2: a picture is a sprite's number or an image's name", face({ 1, 2, 3, 4 }, { "road" }))
  expect_error("face 2 needs a color or a picture", face({ 1, 2, 3, 4 }))
end

tests["a billboard with something missing"] = function()
  Poly3D.begin({})
  ---@diagnostic disable-next-line: missing-parameter
  expect_error("billboard needs a place", function() Poly3D.billboard("tree") end)
  expect_error("billboard needs a place", function() Poly3D.billboard("tree", Poly3D.move(0, 0, 9), 2) end)
  ---@diagnostic disable-next-line: missing-parameter
  expect_error("billboard needs a height", function() Poly3D.billboard("tree", {}) end)
  Poly3D.finish()
  expect_error("call begin before billboard", function() Poly3D.billboard("tree", {}, 2) end)
end

return tests

-- What the game gets wrong is an error that says so, at the game's line.

local Expect = require("expect")
require("fixture")
local Poly3D = require("poly3d")

---@diagnostic disable: param-type-mismatch, missing-parameter, assign-type-mismatch, missing-fields

local tests = {}

local function expect_error(part, call)
  local passed, problem = pcall(call)
  Expect.equal(passed, false, "the success of the call that " .. part)
  Expect.contains(problem, part, "the error")
  Expect.contains(problem, "mistakes.lua:", "the error")
end

local function draw(mesh)
  Poly3D.begin({})
  Poly3D.draw(mesh, {})
end

local BOX = Poly3D.box(1, 1, 1, 9)

tests["drawing outside begin and finish is an error"] = function()
  Poly3D.begin({})
  Poly3D.finish()
  expect_error("call begin before draw", function() Poly3D.draw(BOX, {}) end)
  expect_error("call begin before billboard", function() Poly3D.billboard("tree", {}, 2) end)
  expect_error("call begin before finish", function() Poly3D.finish() end)
end

tests["a scene without a 3D camera, or a mesh without a place, is an error"] = function()
  expect_error("needs a 3D camera", function() Poly3D.begin() end)
  expect_error("needs a 3D camera", function() Poly3D.to_screen(nil, 0, 0, 5) end)
  Poly3D.begin({})
  expect_error("needs a place", function() Poly3D.draw(BOX) end)
  expect_error("needs a place", function() Poly3D.place() end)
end

tests["an error names the field of a place or a 3D camera that isn't a number"] = function()
  expect_error("the 3D camera's yaw isn't a number", function() Poly3D.begin({ yaw = "left" }) end)
  expect_error("the 3D camera's zoom isn't a number", function() Poly3D.begin({ zoom = {} }) end)
  expect_error("the 3D camera's horizon isn't a number", function() Poly3D.begin({ horizon = "high" }) end)
  expect_error("the 3D camera's x isn't a number", function() Poly3D.to_screen({ x = true }, 0, 0, 5) end)
  expect_error("to_screen needs a point", function() Poly3D.to_screen({}, 0, 0) end)
  Poly3D.begin({})
  for _, field in ipairs({ "x", "y", "z", "pitch", "yaw", "roll", "scale" }) do
    local place = { [field] = {} }
    expect_error("the place's " .. field .. " isn't a number", function() Poly3D.draw(BOX, place) end)
    expect_error("the place's " .. field .. " isn't a number", function() Poly3D.place(place) end)
  end
  for _, field in ipairs({ "x", "y", "z", "scale" }) do -- a billboard has no use for the others
    expect_error("the place's " .. field .. " isn't a number", function() Poly3D.billboard("tree", { [field] = true }, 2) end)
  end
  local matrix = Poly3D.move(0, 0, 9)
  matrix[7] = nil
  expect_error("a matrix needs 12 numbers", function() Poly3D.draw(BOX, matrix) end)
end

tests["an error says what is wrong with the fog"] = function()
  local function begin(fog) return function() Poly3D.begin({}, fog) end end
  expect_error("a fog needs three numbers: color, from and to", begin({ color = 1, from = 10 }))
  expect_error("a fog needs three numbers: color, from and to", begin({ from = 10, to = 20 }))
  expect_error("a fog needs three numbers: color, from and to", begin(5))
  expect_error("a fog's from is 0 or more, and its to is more than that", begin({ color = 1, from = 20, to = 20 }))
  expect_error("a fog's from is 0 or more, and its to is more than that", begin({ color = 1, from = -1, to = 20 }))
end

tests["a color that isn't a number is an error"] = function()
  Poly3D.begin({})
  expect_error("draw's color isn't a number", function() Poly3D.draw(BOX, {}, "red") end)
  expect_error("billboard's color isn't a number", function() Poly3D.billboard("tree", {}, 2, "red") end)
end

tests["an alpha that isn't a number is an error"] = function()
  Poly3D.begin({})
  expect_error("draw's alpha isn't a number", function() Poly3D.draw(BOX, {}, nil, "half") end)
  expect_error("billboard's alpha isn't a number", function() Poly3D.billboard("tree", {}, 2, nil, false, {}) end)
end

tests["an error names what a mesh is missing"] = function()
  local points = { { 0, 0, 5 }, { 0, 1, 5 }, { 1, 0, 5 } }
  local function faces(...)
    local list = { ... }
    return function() draw({ points = points, faces = list }) end
  end
  expect_error("needs points and faces", function() draw(nil) end)
  expect_error("needs points and faces", function() draw({ points = points }) end)
  expect_error("point 1 needs three numbers", function() draw({ points = { { 1, 2 } }, faces = {} }) end)
  expect_error("point 2 needs three numbers", function() draw({ points = { { 1, 2, 3 }, 4 }, faces = {} }) end)
  expect_error("face 1 needs three or four corners", faces({ 1, 2, color = 9 }))
  expect_error("face 2 needs three or four corners", faces({ 1, 2, 3, color = 9 }, 7))
  expect_error("face 1 has no point 4", faces({ 1, 2, 4, color = 9 }))
  expect_error("face 1 needs a color or a picture", faces({ 1, 2, 3 }))
  expect_error("face 1: a color is a number", faces({ 1, 2, 3, color = "red" }))
  expect_error("face 1: a color is a number", faces({ 1, 2, 3, picture = "road", uv = { 0, 0, 1, 0, 1, 1 }, color = "red" }))
end

tests["a sprite is an error until the library knows the sheet's columns"] = function()
  package.loaded["poly3d"] = nil
  local Fresh = require("poly3d")
  package.loaded["poly3d"] = Poly3D
  Fresh.begin({})
  local floor = Fresh.floor(2, 2, { picture = 3 })
  expect_error("call Poly3D.set_sheet_columns", function() Fresh.draw(floor, {}) end)
  expect_error("call Poly3D.set_sheet_columns", function() Fresh.billboard(3, {}, 2) end)
  for _, columns in ipairs({ 0, 2.5, "8" }) do
    expect_error("set_sheet_columns needs a whole number", function() Fresh.set_sheet_columns(columns) end)
  end
end

tests["a picture that is no sprite's number and no name is an error"] = function()
  Poly3D.begin({})
  expect_error("a picture is a sprite's number or an image's name", function() Poly3D.billboard({}, {}, 2) end)
  for _, sprite in ipairs({ 0, -3, 1.5 }) do
    expect_error("a sprite's number is a whole one, from 1 up", function() Poly3D.billboard(sprite, {}, 2) end)
  end
  local wall = Poly3D.wall(2, 2, { picture = 1 })
  wall.faces[1].picture = 0
  expect_error("face 1: a sprite's number is a whole one, from 1 up", function() draw(wall) end)
end

tests["an error names the face whose picture or uv is wrong"] = function()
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
end

tests["a ready-made mesh without a size, a color or a picture is an error where it's made"] = function()
  expect_error("box needs a width, a height and a depth", function() Poly3D.box(1, 1) end)
  expect_error("floor needs a width and a depth", function() Poly3D.floor(1, "2", 9) end)
  expect_error("wall needs a width and a height", function() Poly3D.wall() end)
  local surface_error = "needs a color, or a table with a picture"
  expect_error("box " .. surface_error, function() Poly3D.box(1, 1, 1) end)
  expect_error("box " .. surface_error, function() Poly3D.box(1, 1, 1, 9, "crate") end)
  expect_error("box " .. surface_error, function() Poly3D.box(1, 1, 1, 9, 9, {}) end)
  expect_error("floor " .. surface_error, function() Poly3D.floor(1, 1, "track") end)
  expect_error("wall " .. surface_error, function() Poly3D.wall(1, 1, { "hedge" }) end)
  expect_error("a tile's size is above 0", function() Poly3D.floor(1, 1, { picture = "road" }, 0) end)
  expect_error("a tile's size is above 0", function() Poly3D.wall(1, 1, { picture = "road" }, 1, "2") end)
end

tests["a billboard without a place or a height is an error"] = function()
  Poly3D.begin({})
  expect_error("billboard needs a place", function() Poly3D.billboard("tree") end)
  expect_error("billboard needs a place", function() Poly3D.billboard("tree", Poly3D.move(0, 0, 9), 2) end)
  expect_error("billboard needs a height", function() Poly3D.billboard("tree", {}) end)
end

return tests

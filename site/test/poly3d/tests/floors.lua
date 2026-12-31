-- Floors: which part of the picture is where, also under the viewer and far away.

local Expect = require("expect")
local Fixture = require("fixture")
local Poly3D = require("poly3d")

local drawn, expect_texture = Fixture.drawn, Fixture.expect_texture
local RIGHT_ANGLE = math.pi / 2

local tests = {}

tests["a floor shows its image once, with the image's top far away"] = function()
  -- From 10 above, looking down, one unit is 16 pixels.
  local floor = drawn(Poly3D.floor(8, 4, { picture = "road" }), {}, { y = 10, pitch = -RIGHT_ANGLE })
  Expect.equal(floor.options.image, "road", "the image")
  Expect.equal(floor.options.rect, nil, "the rect")
  Expect.equal(floor[1].color, gfx.COLOR_TRUE_WHITE, "the tint")
  expect_texture(floor, 160, 90, 32, 16) -- the middle of 64x32
  expect_texture(floor, 160 - 48, 90 - 24, 8, 4) -- near the image's top left
  Expect.equal(Fixture.texture_at(floor, 160 + 65, 90), nil, "beside the floor")
end

tests["an image repeats once for every tile's size"] = function()
  local floor = drawn(Poly3D.floor(16, 8, { picture = "road" }, 4, 2), {}, { y = 10, pitch = -RIGHT_ANGLE })
  -- One tile is 64 by 32 pixels, both on screen and in the image.
  expect_texture(floor, 160, 90, 2 * 64, 2 * 32)
  expect_texture(floor, 170, 85, 2 * 64 + 10, 2 * 32 - 5)
end

tests["a floor of one sprite repeats that cell of the sheet"] = function()
  local floor = drawn(Poly3D.floor(200, 200, { picture = 6 }, 2), {}, { y = 10, pitch = -RIGHT_ANGLE })
  local options = floor.options
  Expect.equal(options.sheet, true, "the sheet")
  -- The sixth cell is the second one of the second row.
  for field, wanted in pairs({ x = 16, y = 16, w = 16, h = 16 }) do
    Expect.equal(options.rect[field], wanted, "the rect's " .. field)
  end
  Expect.equal(#floor, 2, "triangles of 10,000 tiles")
  -- 50 tiles to the middle. One is two units, so 32 pixels on screen.
  expect_texture(floor, 160, 90, 50 * 16, 50 * 16)
  expect_texture(floor, 160 + 16, 90, 50 * 16 + 8, 50 * 16)
end

-- What the floor at y = 0 has at x, y on screen: a line from the viewer, through
-- that place on screen, until it meets the ground.
local function ground_at(camera, x, y)
  local ahead_x, ahead_y, ahead_z = Poly3D.apply(
    Poly3D.turn(camera.pitch, camera.yaw, camera.roll), (x - 160) / 160, (90 - y) / 160, 1)
  if ahead_y >= 0 then return nil end
  local far = -camera.y / ahead_y
  return camera.x + ahead_x * far, camera.z + ahead_z * far, far
end

tests["a floor covers everything below the horizon, and its picture stays in place"] = function()
  local mesh = Poly3D.floor(4000, 4000, { picture = "road" }, 10)
  for _, camera in ipairs({
    { x = 3, y = 2, z = -7, pitch = 0, yaw = 0, roll = 0 },
    { x = -120, y = 4, z = 310, pitch = -0.3, yaw = 0.8, roll = 0 },
    { x = 0, y = 30, z = 0, pitch = -1.2, yaw = -2.5, roll = 0.4 },
    { x = 55, y = 1.5, z = 55, pitch = 0.2, yaw = 4, roll = -0.6 },
  }) do
    local floor = drawn(mesh, {}, camera)
    Fixture.each_corner(floor, function(corner)
      Expect.equal(corner.distance >= 1, true, "a corner at " .. corner.distance .. " is far enough")
    end)
    local seen = 0
    -- Not on whole pixels, where a point could be right between two triangles.
    for y = 0.37, 180, 9 do
      for x = 0.41, 320, 13 do
        local ground_x, ground_z, far = ground_at(camera, x, y)
        -- Nearer than 1, everything is cut away.
        if ground_x and ground_z and far > 1 and math.abs(ground_x) < 1990 and math.abs(ground_z) < 1990 then
          expect_texture(floor, x, y, (ground_x + 2000) / 10 * 64, (2000 - ground_z) / 10 * 32)
          seen = seen + 1
        end
      end
    end
    Expect.equal(seen > 100, true, seen .. " places looked at")
  end
end

tests["a floor lies where its place is, and can be tinted"] = function()
  local floor = Fixture.scene({ y = 10, pitch = -RIGHT_ANGLE }, function()
    Poly3D.draw(Poly3D.floor(8, 4, { picture = "road" }), { x = 1 }, gfx.COLOR_PINK)
  end)[1]
  expect_texture(floor, 160 + 16, 90, 32, 16)
  Expect.equal(floor[1].color, gfx.COLOR_PINK, "the tint")
end

tests["a floor isn't seen from below"] = function()
  Expect.equal(#drawn(Poly3D.floor(8, 4, { picture = "road" }), {}, { y = -5, pitch = RIGHT_ANGLE }), 0, "triangles")
end

tests["a floor takes a plain color, or a picture with a tint"] = function()
  local above = { y = 10, pitch = -RIGHT_ANGLE }
  local plain = drawn(Poly3D.floor(8, 4, gfx.COLOR_GREEN), {}, above)
  Expect.equal(plain.source, "flat", "the plain one's source")
  Expect.equal(plain[1].color, gfx.COLOR_GREEN, "its color")
  local tinted = drawn(Poly3D.floor(8, 4, { picture = "road", color = gfx.COLOR_PINK }), {}, above)
  Expect.equal(tinted.source, "road", "the tinted one's source")
  Expect.equal(tinted[1].color, gfx.COLOR_PINK, "its tint")
end

tests["a floor is plain data"] = function()
  Fixture.expect_plain_data(Poly3D.floor(8, 4, { picture = "road" }, 2))
end

return tests

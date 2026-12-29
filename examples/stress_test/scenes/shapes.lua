-- One unit of load: a shape is drawn with its own call, always in the same
-- place.
--
-- Exactly: a filled rectangle, a filled circle, a line and a filled
-- triangle, taking turns in that order. Each fills a box of 16 x 16 pixels,
-- at a random whole pixel where all of it is on the screen:
--   rectangle  16 x 16, red
--   circle     radius 8, green
--   line       from the top left corner to the bottom right one, yellow
--   triangle   from the middle of the top edge to both bottom corners, blue

local Rng = require("rng")

local SIZE = 16 -- of the box, in pixels
local HALF = 8
local KINDS = { "rectangle", "circle", "line", "triangle" }

local function new_shape(rng, kind)
  return {
    kind = kind,
    x = Rng.int(rng, 0, neko.GAME_W - SIZE),
    y = Rng.int(rng, 0, neko.GAME_H - SIZE),
  }
end

local Shapes = {
  name = "Shapes",
  unit = "shapes",
  start_load = 200,
}

function Shapes.enter(data)
  data.shapes = {}
end

function Shapes.set_load(data, load)
  local shapes = data.shapes
  for i = #shapes + 1, load do
    shapes[i] = new_shape(data.rng, KINDS[(i - 1) % #KINDS + 1])
  end
  for i = #shapes, load + 1, -1 do
    shapes[i] = nil
  end
end

-- The shapes stay where they are, so that only drawing them is measured.
function Shapes.update() end

function Shapes.draw(data)
  local rect_fill, circ_fill, line, tri_fill = gfx.rect_fill, gfx.circ_fill, gfx.line, gfx.tri_fill
  local red, green, yellow, blue = gfx.COLOR_RED, gfx.COLOR_GREEN, gfx.COLOR_YELLOW, gfx.COLOR_BLUE
  local shapes = data.shapes
  for i = 1, #shapes do
    local shape = shapes[i]
    local kind, x, y = shape.kind, shape.x, shape.y
    if kind == "rectangle" then
      rect_fill(x, y, SIZE, SIZE, red)
    elseif kind == "circle" then
      circ_fill(x + HALF, y + HALF, HALF, green)
    elseif kind == "line" then
      line(x, y, x + SIZE, y + SIZE, yellow)
    else
      tri_fill(x + HALF, y, x, y + SIZE, x + SIZE, y + SIZE, blue)
    end
  end
end

return Shapes

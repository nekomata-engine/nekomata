-- One unit of load: a label of 16 characters is put together and drawn, and
-- 4 of its characters change every frame.
--
-- Exactly: "Enemy score " and a number of 4 digits, with leading zeros, such
-- as "Enemy score 0042". The number starts at a random one from 0 to 9999
-- and grows by 1111 a frame, keeping only its last 4 digits (9999 becomes
-- 1110), so all 4 digits change every time. A label is white, in the
-- engine's own font, where 16 characters are 96 pixels wide and 16 high. It
-- stays at a random whole pixel where all of it is on the screen.

local Rng = require("rng")

local LABEL = "Enemy score %04d"
local LABEL_W = 96
local LABEL_H = 16
local NUMBERS = 10000
local NUMBER_STEP = 1111 -- per frame

local function new_label(rng)
  return {
    number = Rng.int(rng, 0, NUMBERS - 1),
    x = Rng.int(rng, 0, neko.GAME_W - LABEL_W),
    y = Rng.int(rng, 0, neko.GAME_H - LABEL_H),
  }
end

local Text = {
  name = "Text",
  unit = "labels",
  start_load = 100,
}

function Text.enter(data)
  data.labels = {}
end

function Text.set_load(data, load)
  local labels = data.labels
  for i = #labels + 1, load do
    labels[i] = new_label(data.rng)
  end
  for i = #labels, load + 1, -1 do
    labels[i] = nil
  end
end

function Text.update(data)
  local labels = data.labels
  for i = 1, #labels do
    local label = labels[i]
    label.number = (label.number + NUMBER_STEP) % NUMBERS
  end
end

function Text.draw(data)
  local text, format, white = gfx.text, string.format, gfx.COLOR_WHITE
  local labels = data.labels
  for i = 1, #labels do
    local label = labels[i]
    text(format(LABEL, label.number), label.x, label.y, white)
  end
end

return Text

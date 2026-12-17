-- Presets example: every factory preset, by its file name. The files in
-- instruments/ are the engine's factory presets, their only copy: the
-- instrument editor's preset picker lists them, and its New copies one into
-- your project as `<name>_1`.
--
-- Open them with `nekomata tools examples/presets`; a saved edit plays here
-- at the next live reload.
--
--   UP / DOWN    : pick a preset
--   BTN1 (J / A) : play it at its own pitch
--   BTN2 (K / B) : play it at middle C

-- Every file in instruments/, in the picker's order: by category, then by
-- name. A new preset file goes here too.
PRESETS = {
  "fx_blip",
  "fx_coin",
  "fx_hit",
  "fx_jump",
  "fx_laser",
}

local MIDDLE_C = 261.63
local ROW_H = 10
local TOP = 20

local instruments = {}
for i, name in ipairs(PRESETS) do
  instruments[i] = require("instruments." .. name)
end

-- Plays preset `i`, at `freq` if given, and returns its voice.
function Play(i, freq)
  local instrument = instruments[i]
  if freq then
    local at = {}
    for k, v in pairs(instrument) do at[k] = v end
    at.freq = freq
    instrument = at
  end
  return synth.sfx(instrument)
end

function _config()
  return {
    name = "Presets -- the factory presets",
    touch_buttons = { input.UP, input.DOWN, input.BTN1, input.BTN2 },
  }
end

function _init()
  State = { at = 1, scroll = 0 }
end

function _update()
  local n = #PRESETS
  if input.pressed(input.DOWN) then State.at = State.at % n + 1 end
  if input.pressed(input.UP) then State.at = (State.at - 2) % n + 1 end
  if input.pressed(input.BTN1) then Play(State.at) end
  if input.pressed(input.BTN2) then Play(State.at, MIDDLE_C) end

  -- Keep the picked row on screen.
  local rows = math.floor((neko.GAME_H - TOP - 16) / ROW_H)
  if State.at <= State.scroll then State.scroll = State.at - 1 end
  if State.at > State.scroll + rows then State.scroll = State.at - rows end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.text("factory presets: instruments/<name>.lua", 8, 6, gfx.COLOR_WHITE)
  local rows = math.floor((neko.GAME_H - TOP - 16) / ROW_H)
  for row = 1, rows do
    local i = State.scroll + row
    local name = PRESETS[i]
    if not name then break end
    local y = TOP + (row - 1) * ROW_H
    local color = gfx.COLOR_LIGHT_GRAY
    if i == State.at then
      gfx.rect_fill(4, y - 1, neko.GAME_W - 8, ROW_H, gfx.COLOR_DARK_PURPLE)
      color = gfx.COLOR_YELLOW
    end
    gfx.text(name .. ".lua", 8, y, color)
  end
  gfx.text("UP/DOWN pick   BTN1 play   BTN2 at C4", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

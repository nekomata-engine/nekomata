-- The start screen: all scenes, each scene, and fullscreen, as buttons in two
-- columns. The list is made from the scenes there are, and its rows get lower
-- when there are more.

local Buttons = require("buttons")
local Layout = require("layout")
local Platform = require("platform")
local Scenes = require("scenes")

local StartScreen = {}

local ALL_SCENES = "All scenes"
local FULLSCREEN = "Fullscreen"

local MARGIN = Layout.MARGIN
local TOP = 2 * (MARGIN + Layout.LINE_HEIGHT) -- of the buttons, below two lines of text
local COLUMNS = 2
local GAP = 3
local MAX_ROW_HEIGHT = 27

local function fullscreen_label()
  if not Platform.knows_fullscreen() then return "Fullscreen (tap or key)" end
  return neko.is_fullscreen() and "Fullscreen: on" or "Fullscreen: off"
end

local function place_buttons()
  local buttons = { { name = ALL_SCENES, label = ALL_SCENES } }
  for _, scene in ipairs(Scenes) do
    buttons[#buttons + 1] = { name = scene.name, label = scene.name, scene = scene }
  end
  if Platform.offers_fullscreen() then
    buttons[#buttons + 1] = { name = FULLSCREEN, label = fullscreen_label() }
  end
  local rows = math.ceil(#buttons / COLUMNS)
  local height = math.min(neko.GAME_H - TOP - MARGIN, rows * (MAX_ROW_HEIGHT + GAP) - GAP)
  local area = { x = MARGIN, y = TOP, w = neko.GAME_W - 2 * MARGIN, h = height }
  for i, cell in ipairs(util.grid(area, COLUMNS, rows, { gap = GAP })) do
    local button = buttons[i]
    if button then
      button.x, button.y, button.w, button.h = cell.x, cell.y, cell.w, cell.h
    end
  end
  return buttons
end

-- Where the direction pressed this frame leads from button `at` of `count`.
local function move(at, count)
  local column = (at - 1) % COLUMNS + 1
  local to = at
  if input.pressed(input.LEFT) and column > 1 then to = at - 1 end
  if input.pressed(input.RIGHT) and column < COLUMNS then to = at + 1 end
  if input.pressed(input.UP) then to = at - COLUMNS end
  if input.pressed(input.DOWN) then to = at + COLUMNS end
  return to >= 1 and to <= count and to or at
end

-- Runs one frame. `picked` is the button the keyboard and gamepads are on, by
-- its place in the list. Returns the new one, and the list of scenes to run
-- once the player has chosen.
function StartScreen.update(picked, pointer)
  local buttons = place_buttons()
  picked = move(math.min(picked, #buttons), #buttons)

  local used = Buttons.used(buttons, pointer)
  local by_gamepad = false
  if not used and input.pressed(input.BTN1) then
    used = buttons[picked].name
    by_gamepad = input.last_source() == input.SOURCE_GAMEPAD
  end
  if used == FULLSCREEN then
    if not by_gamepad or Platform.gamepad_switches_fullscreen() then neko.toggle_fullscreen() end
  elseif used == ALL_SCENES then
    return picked, Scenes
  end
  for _, button in ipairs(buttons) do
    if button.scene and button.name == used then return picked, { button.scene } end
  end
  return picked
end

local function describe_controls()
  if input.last_source() == input.SOURCE_GAMEPAD then
    return string.format("D-pad: choose  %s: start", input.mapping_for(input.BTN1) or "?")
  elseif not Platform.shows_keys() then
    return "Tap to start"
  end
  local keys = {}
  for i, action in ipairs({ input.UP, input.LEFT, input.DOWN, input.RIGHT }) do
    keys[i] = input.mapping_for(action) or "?"
  end
  return string.format("%s: choose  %s: start", table.concat(keys, " "), input.mapping_for(input.BTN1) or "?")
end

function StartScreen.draw(picked, pointer)
  local controls = describe_controls()
  gfx.text("Stress test", MARGIN, MARGIN, gfx.COLOR_YELLOW)
  gfx.text(controls, neko.GAME_W - MARGIN - neko.measure_text(controls), MARGIN, gfx.COLOR_LIGHT_GRAY)
  if not Platform.knows_fullscreen() or not Platform.covers_screen() then
    gfx.text("Go fullscreen first: a shader costs more in it", MARGIN, MARGIN + Layout.LINE_HEIGHT, gfx.COLOR_WHITE)
  end
  local buttons = place_buttons()
  Buttons.draw(buttons, pointer, buttons[math.min(picked, #buttons)].name)
end

return StartScreen

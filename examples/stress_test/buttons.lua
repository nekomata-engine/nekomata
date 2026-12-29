-- Buttons on the screen, for the mouse and for a finger, which the engine
-- reports as the mouse on a touch screen. Each can have an input action too,
-- for the keyboard and gamepads.
--
-- A button is a rectangle with
--   name    what Buttons.used returns
--   label   the text on it
--   action  optional: the input action that does the same, such as input.BTN1

local Platform = require("platform")

local Buttons = {}

-- What the mouse or finger is doing, for the caller to keep between frames.
-- `on` is the name of the button it went down on, nil when there is none.
function Buttons.new_pointer()
  return { x = 0, y = 0, on = nil }
end

local function name_under(buttons, pointer)
  for _, button in ipairs(buttons) do
    if util.point_in_rect(pointer, button) then return button.name end
  end
end

-- The name of the button used this frame, if any. A tap or click counts when
-- it lifts: a browser only gives a finger fullscreen after that, and sliding
-- off the button cancels it. The next screen needs a new press.
function Buttons.used(buttons, pointer)
  for _, button in ipairs(buttons) do
    if button.action and input.pressed(button.action) then
      pointer.on = nil
      return button.name
    end
  end
  -- Once a finger has lifted, its last place is the one that counts.
  if input.mouse_held(input.MOUSE_LEFT) then
    pointer.x, pointer.y = input.mouse()
  end
  if input.mouse_pressed(input.MOUSE_LEFT) then
    pointer.on = name_under(buttons, pointer)
  elseif input.mouse_released(input.MOUSE_LEFT) then
    local on = pointer.on
    pointer.on = nil
    if on and on == name_under(buttons, pointer) then return on end
  end
end

-- The label, with the key or gamepad button that does the same. A phone has
-- none until a gamepad is used.
local function full_label(button)
  if not button.action then return button.label end
  if not Platform.shows_keys() and input.last_source() ~= input.SOURCE_GAMEPAD then return button.label end
  local key = input.mapping_for(button.action)
  return key and string.format("%s (%s)", button.label, key) or button.label
end

-- Draws the buttons. The one called `picked`, if any, stands out.
function Buttons.draw(buttons, pointer, picked)
  for _, button in ipairs(buttons) do
    local fill = gfx.COLOR_DARK_BLUE
    if pointer.on == button.name then
      fill = gfx.COLOR_INDIGO
    elseif picked == button.name then
      fill = gfx.COLOR_DARK_GREEN
    end
    gfx.rect_fill(button.x, button.y, button.w, button.h, fill)
    gfx.rect(button.x, button.y, button.w, button.h, picked == button.name and gfx.COLOR_YELLOW or gfx.COLOR_LIGHT_GRAY)
    local label = full_label(button)
    local w, h = neko.measure_text(label)
    gfx.text(label, button.x + math.floor((button.w - w) / 2), button.y + math.floor((button.h - h) / 2), gfx.COLOR_WHITE)
  end
end

return Buttons

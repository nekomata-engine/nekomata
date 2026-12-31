-- What the scenes share: text with a shadow, and the names of the buttons.
-- The scenes keep the bottom left and right free, and the middle of the top: a
-- touch overlay has its buttons there.

local Hud = {}

---@param scale? integer
function Hud.text(text, x, y, color, scale)
  scale = scale or 1
  gfx.text_ex(text, x + scale, y + scale, scale, 0, gfx.COLOR_BLACK, 1, 0)
  gfx.text_ex(text, x, y, scale, 0, color, 1, 0)
end

---@param scale? integer
function Hud.centered(text, y, color, scale)
  Hud.text(text, (neko.GAME_W - neko.measure_text(text, scale)) / 2, y, color, scale)
end

function Hud.right_aligned(text, y, color)
  Hud.text(text, neko.GAME_W - neko.measure_text(text) - 6, y, color)
end

-- Whether to name the touch overlay's buttons: the engine counts them as a
-- keyboard, so `input.mapping_for` would name a key. nekomata 4.4.0 can't tell
-- whether the overlay shows.
local function is_on_touch()
  return input.touch_overlay_visible and input.touch_overlay_visible()
    and input.last_source() ~= input.SOURCE_GAMEPAD
end

local TOUCH_NAMES = { [input.BTN1] = "Button 1", [input.BTN2] = "Button 2" }

-- What an action is called on the keyboard, gamepad or touch overlay in use.
function Hud.button(action)
  if is_on_touch() then return TOUCH_NAMES[action] end
  return input.mapping_for(action) or "button"
end

function Hud.stick()
  if is_on_touch() then
    local stick = _config().touch_stick
    return (stick == "left" or stick == "both") and "Stick" or "D-pad"
  end
  return input.last_source() == input.SOURCE_GAMEPAD and "Left stick" or "WASD"
end

return Hud

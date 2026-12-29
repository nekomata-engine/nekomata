-- What the scenes share: text with a shadow, and the names of the buttons.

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

-- What an action is called on the keyboard or gamepad in use.
function Hud.button(action)
  return input.mapping_for(action) or "button"
end

function Hud.stick()
  return input.last_source() == input.SOURCE_GAMEPAD and "Left stick" or "WASD"
end

return Hud

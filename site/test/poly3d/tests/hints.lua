-- What the demo's hints call the buttons, on each kind of input.

local Expect = require("expect")

local tests = {}

-- Runs `check` with a fresh scenes/hud.lua, and puts the engine's functions back.
local function with_input(options, check)
  local config, source, overlay_visible, mapping_for =
    _config, input.last_source, input.touch_overlay_visible, input.mapping_for
  _config = function() return { touch_stick = options.touch_stick } end
  local now = { source = input.SOURCE_KEYBOARD, sees_overlay = options.sees_overlay }
  ---@diagnostic disable: duplicate-set-field
  input.last_source = function() return now.source end
  input.touch_overlay_visible = function() return now.sees_overlay end
  input.mapping_for = function() return now.source == input.SOURCE_GAMEPAD and "A" or "J" end
  ---@diagnostic enable: duplicate-set-field
  package.loaded["scenes.hud"] = nil
  local passed, problem = pcall(check, require("scenes.hud"), now)
  _config, input.last_source, input.touch_overlay_visible, input.mapping_for =
    config, source, overlay_visible, mapping_for
  if not passed then error(problem, 0) end
end

local function expect_hints(hud, stick, button)
  Expect.equal(hud.stick(), stick)
  Expect.equal(hud.button(input.BTN1), button)
end

tests["the hints name the touch buttons while the player sees them, until a gamepad is used"] = function()
  with_input({ sees_overlay = true }, function(hud, now)
    expect_hints(hud, "D-pad", "Button 1")
    now.source = input.SOURCE_GAMEPAD
    expect_hints(hud, "Left stick", "A")
  end)
end

tests["the hints name keys until the touch buttons appear"] = function()
  with_input({ sees_overlay = false }, function(hud, now)
    expect_hints(hud, "WASD", "J")
    now.sees_overlay = true
    expect_hints(hud, "D-pad", "Button 1")
  end)
end

tests["with the touch stick for moving, the hints name it"] = function()
  with_input({ sees_overlay = true, touch_stick = "left" }, function(hud)
    expect_hints(hud, "Stick", "Button 1")
  end)
end

tests["on nekomata 4.4.0, which can't tell, the hints name keys"] = function()
  with_input({}, function(hud)
    input.touch_overlay_visible = nil
    expect_hints(hud, "WASD", "J")
  end)
end

return tests

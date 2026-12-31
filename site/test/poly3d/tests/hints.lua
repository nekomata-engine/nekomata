-- What the demo's hints call the buttons, on each kind of input.

local Expect = require("expect")

local tests = {}

-- Runs `check` with a fresh scenes/hud.lua, and puts the engine's functions back.
local function with_input(options, check)
  local platform, config, source, touch_pressed, mapping_for =
    neko.PLATFORM, _config, input.last_source, input.touch_pressed, input.mapping_for
  neko.PLATFORM = options.platform or "web"
  _config = function()
    return { touch_buttons = options.has_overlay and { input.BTN1 } or nil, touch_stick = options.touch_stick }
  end
  local now = { source = input.SOURCE_KEYBOARD, is_touching = false }
  ---@diagnostic disable: duplicate-set-field
  input.last_source = function() return now.source end
  input.touch_pressed = function(i) return now.is_touching and i == 2 end
  input.mapping_for = function() return now.source == input.SOURCE_GAMEPAD and "A" or "J" end
  ---@diagnostic enable: duplicate-set-field
  package.loaded["scenes.hud"] = nil
  local passed, problem = pcall(check, require("scenes.hud"), now)
  neko.PLATFORM, _config, input.last_source, input.touch_pressed, input.mapping_for =
    platform, config, source, touch_pressed, mapping_for
  if not passed then error(problem, 0) end
end

local function expect_hints(hud, stick, button)
  hud.watch_touch()
  Expect.equal(hud.stick(), stick)
  Expect.equal(hud.button(input.BTN1), button)
end

tests["on Android the hints name the touch buttons from the start, until a gamepad is used"] = function()
  with_input({ platform = "android", has_overlay = true }, function(hud, now)
    expect_hints(hud, "D-pad", "Button 1")
    now.source = input.SOURCE_GAMEPAD
    expect_hints(hud, "Left stick", "A")
  end)
end

tests["elsewhere the hints name keys until the first touch, and touch buttons from then on"] = function()
  with_input({ has_overlay = true }, function(hud, now)
    expect_hints(hud, "WASD", "J")
    now.is_touching = true
    expect_hints(hud, "D-pad", "Button 1")
    now.is_touching = false
    expect_hints(hud, "D-pad", "Button 1")
  end)
end

tests["with the touch stick for moving, the hints name it"] = function()
  with_input({ platform = "android", has_overlay = true, touch_stick = "left" }, function(hud)
    expect_hints(hud, "Stick", "Button 1")
  end)
end

tests["without a touch overlay the hints name keys, as the website's own buttons do"] = function()
  with_input({}, function(hud, now)
    now.is_touching = true
    expect_hints(hud, "WASD", "J")
  end)
end

return tests

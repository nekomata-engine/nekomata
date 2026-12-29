-- What differs between the platforms the stress test runs on. Each question
-- has its answer here, and nothing else in the project asks for the platform.

local Platform = {}

-- Whether the player can switch fullscreen. An Android game always covers
-- the screen, whatever the setting says.
function Platform.offers_fullscreen()
  return neko.PLATFORM ~= "android"
end

-- Whether `neko.is_fullscreen()` can be relied on. A web game isn't told when
-- the player leaves fullscreen with Esc or the browser refuses it.
function Platform.knows_fullscreen()
  return neko.PLATFORM ~= "web"
end

-- Whether a gamepad's button can switch fullscreen. A browser gives it after
-- a tap, a click or a key, and refuses a gamepad.
function Platform.gamepad_switches_fullscreen()
  return neko.PLATFORM ~= "web"
end

-- Whether the game covers the screen, as far as it can tell.
function Platform.covers_screen()
  return not Platform.offers_fullscreen() or neko.is_fullscreen()
end

-- Whether to name keys on the screen. A phone has none.
function Platform.shows_keys()
  return neko.PLATFORM ~= "android"
end

return Platform

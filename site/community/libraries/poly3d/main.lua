-- poly3d.lua at work. Each scene is a file in scenes/ that you can start a game
-- from: `flight` has meshes in flat colors, `race` a floor made from an image
-- with sprites on it, and `room` walls with pictures. BTN2 goes to the next one.

Poly3D = require("poly3d")
Poly3D.set_sheet_columns(8) -- sprites.png is 256 pixels wide, and a sprite 32

local Hud = require("scenes.hud")
local Sound = require("scenes.sound")

local SCENES = {
  flight = require("scenes.flight"),
  race = require("scenes.race"),
  room = require("scenes.room"),
}
local NEXT = { flight = "race", race = "room", room = "flight" }

function _config()
  return {
    name = "Poly3D",
    game_id = "engine.nekomata.poly3d",
    sprite_size = 32,
    touch_stick = "left",
    touch_buttons = { input.BTN1, input.BTN2 },
  }
end

-- A scene makes a new State when it starts, and puts its own name in it.
function _init()
  SCENES.flight.start()
end

function _update(dt)
  if input.pressed(input.BTN2) then
    SCENES[NEXT[State.scene]].start()
    Sound.play("fx_next")
  end
  SCENES[State.scene].update(dt)
  Sound.update()
end

function _draw(_dt)
  local triangles = SCENES[State.scene].draw()
  Hud.right_aligned(triangles .. " triangles", 2, gfx.COLOR_LIGHT_GRAY)
  Hud.right_aligned(Hud.button(input.BTN2) .. ": " .. NEXT[State.scene], 14, gfx.COLOR_WHITE)
end

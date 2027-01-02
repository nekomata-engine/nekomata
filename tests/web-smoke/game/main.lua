-- The web smoke test's game (see scripts/web_smoke_test.sh). It plays a
-- tone on its very first frame, the moment the web build's audio has to
-- start, and replays it whenever it ends so the test can listen at any
-- time after that. Its shader, written for OpenGL ES 2 as the manual shows,
-- turns the colors around and moves the picture a little to the left, and
-- graphics.spec.mjs looks at the right edge.

function _config()
  return { name = "Web smoke test" }
end

local TONE = require("instruments.tone")

function _init()
  State = { frames = 0, tone = nil }
  gfx.shader_set("negative")
end

function _update(_dt)
  State.frames = State.frames + 1
  if not (State.tone and synth.is_playing(State.tone)) then
    State.tone = synth.sfx(TONE)
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.rect_fill(0, 0, 16, neko.GAME_H, gfx.COLOR_TRUE_WHITE)
  gfx.text("web smoke test", 4, 4, gfx.COLOR_WHITE)
  gfx.text("frames " .. State.frames, 4, 20, gfx.COLOR_WHITE)
end

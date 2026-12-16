-- Band example: a song kept in pattern files that link instrument files,
-- the files the tools window's Instruments and Patterns tabs make and edit.
--
--   instruments/  one sound per file: bass, lead, pad, kick, hat, coin
--   patterns/     verse and chorus, each linking its tracks' instruments
--
-- Open them with `nekomata tools examples/band` and edit while this game
-- runs: a saved pattern or instrument plays here at the next live reload.
--
--   BTN1 (J / A) : switch between the verse and the chorus
--   BTN2 (K / B) : play the coin instrument as a sound effect

local PARTS = {
  { name = "verse", song = require("patterns.verse") },
  { name = "chorus", song = require("patterns.chorus") },
}
local Coin = require("instruments.coin")

-- Tracks in the order they're drawn. A part leaves out the ones it lacks.
local TRACK_ORDER = { "bass", "lead", "pad", "kick", "hat" }
local TRACK_COLORS = {
  bass = gfx.COLOR_BLUE,
  lead = gfx.COLOR_YELLOW,
  pad = gfx.COLOR_PINK,
  kick = gfx.COLOR_RED,
  hat = gfx.COLOR_GREEN,
}

-- Live reload stops every pattern, which leaves the old handle dead; this
-- flag asks `_update` to start the part again. The handle lives outside
-- `State` because it only lasts until the next reload.
SongStale = true

local function start_song()
  if Song then pattern.stop(Song) end
  local song = PARTS[State.part].song
  Song = pattern.compile(song.tracks, song.opts)
  pattern.play(Song)
  SongStale = false
end

function _config()
  return {
    name = "Band -- instrument and pattern files",
    touch_buttons = { input.BTN1, input.BTN2 },
  }
end

function _init()
  State = { part = 1 }
  SongStale = true
end

function _update()
  if input.pressed(input.BTN1) then
    State.part = State.part % #PARTS + 1
    SongStale = true
  end
  if input.pressed(input.BTN2) then synth.sfx(Coin) end
  if SongStale then start_song() end
end

-- What a step does: "note" starts one, "tie" holds it, "rest" is silent.
local function kind(step)
  local note = type(step) == "table" and step.note or step
  if note == "-" then return "rest" end
  if note == "&" then return "tie" end
  return "note"
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  local part = PARTS[State.part]
  gfx.text(part.name, 8, 8, gfx.COLOR_WHITE)

  local current = Song and pattern.step(Song) or 0
  local x0, y = 40, 28
  for _, name in ipairs(TRACK_ORDER) do
    local steps = part.song.tracks[name]
    if steps then
      gfx.text(name, 8, y, gfx.COLOR_LIGHT_GRAY)
      local w = math.floor((neko.GAME_W - x0 - 8) / #steps)
      for i, step in ipairs(steps) do
        local x = x0 + (i - 1) * w
        local k = kind(step)
        if k == "note" then
          gfx.rect_fill(x, y, w - 1, 8, TRACK_COLORS[name])
        elseif k == "tie" then
          gfx.rect_fill(x, y + 3, w - 1, 2, TRACK_COLORS[name])
        end
        if i - 1 == current then gfx.rect(x, y - 2, w - 1, 12, gfx.COLOR_WHITE) end
      end
      y = y + 16
    end
  end

  gfx.text("BTN1: verse / chorus   BTN2: coin", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

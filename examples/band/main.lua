-- Band example: two songs kept in song files that link instrument files.
--
--   instruments/  one sound per file: bass, lead, pad, kick, hat, coin
--   songs/        verse and chorus, each one row of a phrase per track,
--                 linking the tracks' instruments
--   sends.lua     the default space: the reverb's and delay's settings
--   sends/        two more spaces, cave and hall
--
-- Open the instruments with `nekomata tools examples/band` and edit while
-- this game runs: a saved instrument plays here at the next live reload.
--
--   BTN1 (J / A) : switch between the verse and the chorus
--   BTN2 (K / B) : play the coin instrument as a sound effect
--   BTN3 (L / Y) : switch the space: default, cave, hall
--
-- The lead, pad, hat and coin send some of their sound to the reverb and
-- the delay, so a space switch is heard at once; the tails already ringing
-- ring on under the new settings.

local PARTS = {
  { name = "verse", song = require("songs.verse") },
  { name = "chorus", song = require("songs.chorus") },
}
local Coin = require("instruments.coin")

-- The spaces BTN3 steps through. With no file, `synth.space()` goes back
-- to the default space, sends.lua.
local SPACES = {
  { name = "default" },
  { name = "cave", file = "cave" },
  { name = "hall", file = "hall" },
}

-- Tracks in the order they're drawn. A part leaves out the ones it lacks.
local TRACK_ORDER = { "bass", "lead", "pad", "kick", "hat" }
local TRACK_COLORS = {
  bass = gfx.COLOR_BLUE,
  lead = gfx.COLOR_YELLOW,
  pad = gfx.COLOR_PINK,
  kick = gfx.COLOR_RED,
  hat = gfx.COLOR_GREEN,
}

-- Live reload stops every song, which leaves the old handle dead; this
-- flag asks `_update` to start the part again. The handle lives outside
-- `State` because it only lasts until the next reload.
SongStale = true

local function start_song()
  if Song then song.stop(Song) end
  Song = song.compile(PARTS[State.part].song)
  song.play(Song)
  SongStale = false
end

function _config()
  return {
    name = "Band -- instrument and song files",
    touch_buttons = { input.BTN1, input.BTN2, input.BTN3 },
  }
end

function _init()
  State = { part = 1, space = 1 }
  SongStale = true
end

function _update()
  if input.pressed(input.BTN1) then
    State.part = State.part % #PARTS + 1
    SongStale = true
  end
  if input.pressed(input.BTN2) then synth.sfx(Coin) end
  if input.pressed(input.BTN3) then
    State.space = State.space % #SPACES + 1
    synth.space(SPACES[State.space].file)
  end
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
  local space = "space: " .. SPACES[State.space].name
  gfx.text(space, neko.GAME_W - 8 - neko.measure_text(space), 8, gfx.COLOR_LIGHT_GRAY)

  -- Each track is a cell of the song's one row, playing a phrase of its
  -- own name; its playhead is that cell's position.
  local cells = {}
  for t, chain in ipairs(part.song.rows[1]) do cells[chain] = t - 1 end
  local x0, y = 40, 28
  for _, name in ipairs(TRACK_ORDER) do
    local phrase = part.song.phrases[name]
    if phrase then
      local steps = phrase.steps
      local current = Song and select(3, song.position(Song, cells[name])) or 0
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

  gfx.text("BTN1: verse / chorus   BTN2: coin   BTN3: space", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

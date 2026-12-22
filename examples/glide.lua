-- Glides in songs: a note's `PSL xx` step command glides into it from
-- the pitch the track last played, over xx ticks (six ticks a step).
--
--   While the track's note still sounds it is legato: the same voice
--   moves to the new pitch, with no new attack. Once that note has ended
--   it retriggers: a new note starts at the old pitch and glides, so a
--   short pluck glides too. The second line's instrument sustains
--   (synth.ADSR), so its glides are legato; the first line's decays, so
--   its glides retrigger.
--
--   BTN1 (J / A) : switch between the two lines

-- `note`, gliding in over `ticks` ticks.
local function glide(note, ticks)
  return { note = note, cmd = string.format("PSL%02X", ticks) }
end

local LINES = {
  {
    name = "plucked glides (retrigger)",
    steps = { "A3", glide("C4", 1), "-", "E4", glide("A4", 1), "-", glide("G4", 1), "E4" },
    -- synth.VA as a square.
    instrument = { model = synth.VA, morph = 1, decay = 180 },
  },
  {
    name = "held glides (legato)",
    steps = { "A2", "&", glide("A3", 6), "&", "C3", "&", glide("G2", 6), "-" },
    -- synth.VA as a saw.
    instrument = {
      model = synth.VA,
      timbre = 0,
      morph = 0.48,
      volume = 0.75,
      shape = synth.ADSR,
      attack = 4,
      decay = 80,
      sustain = 0.7,
      release = 60,
    },
  },
}

-- A step as shown on screen: the note, then its command if it has one.
local function label(step)
  if type(step) == "string" then return step end
  return step.note .. (step.cmd and (" " .. step.cmd) or "")
end

-- Live reload stops every song, which leaves the old handle dead; this
-- flag asks `_update` to start the line again. The handle lives outside
-- `State` because it only lasts until the next reload.
SongStale = true

local function start_song()
  if Song then song.stop(Song) end
  local line = LINES[State.line]
  Song = song.compile({
    bpm = 100,
    instruments = { lead = line.instrument },
    phrases = { lead = { steps = line.steps, steps_per_beat = 2, instrument = "lead" } },
    chains = { lead = { "lead" } },
    rows = { { "lead", loop_back = true } },
  })
  song.play(Song)
  SongStale = false
end

function _config()
  return { name = "Glide -- PSL glides", touch_buttons = { input.BTN1 } }
end

function _init()
  State = { line = 1 }
  SongStale = true
end

function _update()
  if input.pressed(input.BTN1) then
    State.line = State.line % #LINES + 1
    SongStale = true
  end
  if SongStale then start_song() end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  local line = LINES[State.line]
  gfx.text(line.name, 8, 8, gfx.COLOR_WHITE)

  local current = Song and select(3, song.position(Song, 0)) or 0
  for i, step in ipairs(line.steps) do
    local y = 28 + (i - 1) * 14
    local color = (i - 1 == current) and gfx.COLOR_YELLOW or gfx.COLOR_LIGHT_GRAY
    gfx.text(label(step), 8, y, color)
  end

  gfx.text("BTN1: switch line", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

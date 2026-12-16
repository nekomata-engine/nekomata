-- Per-step slide in patterns: a step's `slide = true` makes a glide.
--
--   On a note it retriggers: the note starts at the pitch the track last
--   played and glides to its own over the instrument's `slide_ms`.
--   On a tie it is legato: the held note glides to the track's next note
--   over one step, and that note carries on without a new attack. The
--   instrument has to sustain (synth.ADSR) for the held note to still
--   sound.
--
--   BTN1 (J / A) : switch between the two lines

local function slide(note)
  return { note = note, slide = true }
end

local SLIDE_TIE = { note = "&", slide = true }

local LINES = {
  {
    name = "sliding notes (retrigger)",
    steps = { "A3", slide("C4"), "-", "E4", slide("A4"), "-", slide("G4"), "E4" },
    -- synth.VA as a square.
    instrument = { model = synth.VA, morph = 1, decay = 180, slide_ms = 70 },
  },
  {
    name = "sliding ties (legato)",
    steps = { "A2", SLIDE_TIE, "A3", "&", "C3", SLIDE_TIE, "G2", "-" },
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

-- A step as shown on screen: the note, with "/" when it slides.
local function label(step)
  if type(step) == "string" then return step end
  return step.note .. (step.slide and "/" or "")
end

-- Live reload stops every pattern, which leaves the old handle dead; this
-- flag asks `_update` to start the line again. The handle lives outside
-- `State` because it only lasts until the next reload.
SongStale = true

local function start_song()
  if Song then pattern.stop(Song) end
  local line = LINES[State.line]
  Song = pattern.compile({ lead = line.steps }, {
    bpm = 100,
    steps_per_beat = 2,
    instruments = { lead = line.instrument },
  })
  pattern.play(Song)
  SongStale = false
end

function _config()
  return { name = "Glide -- per-step slide", touch_buttons = { input.BTN1 } }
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

  local current = Song and pattern.step(Song) or 0
  for i, step in ipairs(line.steps) do
    local x = 8 + (i - 1) * 38
    local color = (i - 1 == current) and gfx.COLOR_YELLOW or gfx.COLOR_LIGHT_GRAY
    gfx.text(label(step), x, 40, color)
  end

  gfx.text("BTN1: switch line", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

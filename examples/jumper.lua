-- A tiny platformer that shows the synth engine in actual gameplay: every
-- sound is generated on the audio thread (no .wav files), and the arcade
-- "blip" character comes from `slide` -- a per-sample pitch bend in
-- semitones (see synth.sfx in meta/nekomata.lua).
--
--   LEFT / RIGHT : walk
--   BTN1 (J / A) : jump
--
-- Land on platforms, grab the coins. Every sound is synthesized live, each
-- an instrument: one or two parts, each playing a model (synth.VA set to a
-- square or a saw, synth.PARTICLE pinned high for noise):
--   jump  : a square that slides UP   -> classic "boing"
--   land  : a square sliding DOWN with a noise burst -> a short thud
--   coin  : two quick blips a fifth apart -> pickup jingle
--   bass  : a step-sequenced square riff
--   pad   : a sustained saw chord progression (Am -> Em)

local GRAVITY = 520   -- px/s^2
local MOVE_SPEED = 90 -- px/s
local JUMP_VEL = -250 -- px/s (negative = up)

-- Local string helpers: split a delimited string into trimmed tokens, join back.
local function split(s, sep)
  local out = {}
  for tok in s:gmatch("[^" .. sep .. "]+") do
    out[#out + 1] = tok:match("^%s*(.-)%s*$") -- trim
  end
  return out
end

local function join(t, sep)
  return table.concat(t, sep)
end

-- One-shot synth sfx, one instrument each; `slide` is what gives them their
-- arcade shape. synth.VA at `morph = 1` (and `harmonics` and `timbre` at
-- their 0.5 default) is a plain square.
local JUMP = { model = synth.VA, morph = 1, freq = 220, slide = 18, slide_ms = 90, decay = 110 }

-- Two parts sounding as one voice: the square's thud, and a burst of
-- noise pinned at 8.7 kHz whatever the note.
local LAND = {
  freq = 100,
  parts = {
    { model = synth.VA, morph = 1, amp = 0.8, slide = -12, slide_ms = 70, decay = 80 },
    { model = synth.PARTICLE, harmonics = 0, timbre = 1, pin = 8706, amp = 0.42 },
  },
}

-- Two blips: the root, then a fifth up (7.02 semitones) starting 60 ms
-- later -> a little jingle.
local COIN = {
  freq = 880,
  parts = {
    { model = synth.VA, morph = 1, decay = 70 },
    { model = synth.VA, morph = 1, transpose = 7.02, delay = 60, slide = 7, slide_ms = 60, decay = 90 },
  },
}

local function sfx_jump()
  synth.sfx(JUMP)
end

local function sfx_land()
  synth.sfx(LAND)
end

local function sfx_coin()
  synth.sfx(COIN)
end

-- Per-instrument activity meters. Each one spikes to 1 when its instrument
-- sounds and decays back to 0, drawn as a pulsing bar (see draw_meters). The
-- order here is the draw order, top to bottom.
local METERS = {
  { key = "pad",  label = "PAD",  color = gfx.COLOR_INDIGO },
  { key = "bass", label = "BASS", color = gfx.COLOR_ORANGE },
  { key = "jump", label = "JUMP", color = gfx.COLOR_GREEN },
  { key = "land", label = "LAND", color = gfx.COLOR_PEACH },
  { key = "coin", label = "COIN", color = gfx.COLOR_YELLOW },
}
local METER_DECAY = 3.5       -- units/sec; how fast a meter falls back to 0
local PAD_SUSTAIN_LEVEL = 0.5 -- the pad is sustained, so its meter rests here

local BASS_SEQ = "\
  A2, -, A2, -, A2, C3, D3, -, \
  A2, -, A2, -, C3, D3, E3, -, \
  E2, -, E2, -, E3, D3, C3, -, \
  E2, -, E2, -, D3, C3, B2, - \
"

-- Indexable note array for the meter, derived from BASS_SEQ (one source).
local BASS_NOTE_NAMES = split(BASS_SEQ, ",")

local PAD_CHORDS = { { "A3", "C4", "E4" }, { "E3", "G3", "D4" } }
local PAD_CHORD_STEPS = 16 -- steps each chord is held

-- One pad voice: the v-th note of each chord, struck then held with ties.
-- Three voices (one per chord tone) make the pad polyphonic.
local function pad_part(v)
  local steps = {}
  for _, chord in ipairs(PAD_CHORDS) do
    steps[#steps + 1] = chord[v]
    for _ = 2, PAD_CHORD_STEPS do
      steps[#steps + 1] = "&"
    end
  end
  return join(steps, ", ")
end

local PAD_PARTS = { pad_part(1), pad_part(2), pad_part(3) }

-- Shared instrument for all three pad voices: synth.VA as a saw.
local PAD = {
  model = synth.VA,
  timbre = 0,
  morph = 0.48,
  volume = 0.3,
  attack = 400,
  decay = 200,
  sustain = 0.9,
  release = 600,
  shape = synth.ADSR,
}

-- Spike an instrument's meter to full (call when it sounds).
local function bump(key)
  State.meters[key] = 1
end

local function reset_player()
  State.Player = {
    x = neko.GAME_W / 2 - 8,
    y = neko.GAME_H - 26,
    w = 12,
    h = 16,
    vx = 0,
    vy = 0,
    sprite_index = 1,
    land_frames = 0,
    on_ground = false,
  }
end

-- A coin sits a few px above a platform's top edge, centered.
local function coin_on(p)
  return { x = p.x + p.w / 2, y = p.y - 10, r = 4, taken = false }
end

function _config()
  return {
    name = "Jumper -- synth sfx in gameplay",
    touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 },
  }
end

-- The song's notes are top-level data, so edits apply on save. A live
-- reload or reset re-runs this file and stops every song, which leaves
-- the old handle dead; this flag asks `_update` to start the song again.
-- The handle lives in a global outside `State` because it only lasts until
-- the next live reload.
SongStale = true

-- One row of four tracks, each a chain of one phrase: the bass, then the
-- pad's three voices. Every phrase is 32 steps, so they loop together:
-- the row's loop back sends play back to it at its end.
local SONG = {
  bpm = 167,
  instruments = {
    bass = {
      model = synth.VA,
      morph = 1,
      attack = 4,
      hold = 40,
      decay = 120,
    },
    pad = PAD,
  },
  phrases = {
    bass = { steps = BASS_SEQ, steps_per_beat = 2, instrument = "bass" },
    pad1 = { steps = PAD_PARTS[1], steps_per_beat = 2, instrument = "pad" },
    pad2 = { steps = PAD_PARTS[2], steps_per_beat = 2, instrument = "pad" },
    pad3 = { steps = PAD_PARTS[3], steps_per_beat = 2, instrument = "pad" },
  },
  chains = {
    bass = { "bass" },
    pad1 = { "pad1" },
    pad2 = { "pad2" },
    pad3 = { "pad3" },
  },
  rows = { { "bass", "pad1", "pad2", "pad3", loop_back = true } },
}

local function start_song_if_stale()
  if not SongStale then return end
  if Song then song.stop(Song) end -- a no-op if the handle is dead
  Song = song.compile(SONG)
  song.play(Song)
  SongStale = false
end

-- The song's current step (the bass track's, which the pad's keep pace
-- with), or 0 before it has started.
local function song_step()
  if not Song then return 0 end
  local _, _, step = song.position(Song, 0)
  return step or 0
end

function _init()
  State = {}

  State.Ground = { x = 0, y = neko.GAME_H - 10, w = neko.GAME_W, h = 10 }
  State.Platforms = {
    { x = 24,                    y = neko.GAME_H - 44, w = 56, h = 6 },
    { x = neko.GAME_W / 2 - 28, y = neko.GAME_H - 80, w = 56, h = 6 },
    { x = neko.GAME_W - 80,     y = neko.GAME_H - 48, w = 56, h = 6 },
  }

  State.Coins = {}
  for _, p in ipairs(State.Platforms) do
    table.insert(State.Coins, coin_on(p))
  end

  State.Score = 0
  reset_player()

  -- Per-instrument activity meters, all idle to start.
  State.meters = {}
  for _, m in ipairs(METERS) do
    State.meters[m.key] = 0
  end
  State.last_step = 0
end

-- True when player's box overlaps a rect.
local function overlaps(px, py, pw, ph, r)
  return px < r.x + r.w and px + pw > r.x and py < r.y + r.h and py + ph > r.y
end

function _update(dt)
  start_song_if_stale()
  local step = song_step()
  if step ~= State.last_step then
    State.last_step = step
    if BASS_NOTE_NAMES[step % #BASS_NOTE_NAMES + 1] ~= "-" then
      bump("bass")
    end
  end
  -- Decay every meter toward 0.
  for _, m in ipairs(METERS) do
    State.meters[m.key] = math.max(0, State.meters[m.key] - METER_DECAY * dt)
  end
  -- The pad is a sustained voice, so its meter holds at a steady floor
  -- (it never decays to 0) and only flashes brighter on a chord change.
  State.meters.pad = math.max(State.meters.pad, PAD_SUSTAIN_LEVEL)

  local p = State.Player

  -- Horizontal movement.
  if input.held(input.LEFT) then
    p.vx = -MOVE_SPEED
  elseif input.held(input.RIGHT) then
    p.vx = MOVE_SPEED
  else
    p.vx = 0
  end
  p.x += p.vx * dt
  p.x = math.max(0, math.min(neko.GAME_W - p.w, p.x))

  -- Jump (only from the ground).
  if input.pressed(input.BTN1) and p.on_ground then
    p.vy = JUMP_VEL
    p.on_ground = false
    sfx_jump()
    bump("jump")
  end

  -- Gravity + vertical integration. Remember where the feet were *before*
  -- moving: reconstructing it by subtracting (feet - vy*dt) drifts by a
  -- float ULP, which can leave a resting player a hair above the platform
  -- and drop them through a frame after landing.
  local prev_feet = p.y + p.h
  p.vy += GRAVITY * dt
  local was_airborne = not p.on_ground
  p.y += p.vy * dt
  p.on_ground = false

  -- Land on the ground.
  local g = State.Ground
  if p.y + p.h >= g.y and p.vy >= 0 then
    p.y = g.y - p.h
    p.vy = 0
    p.on_ground = true
  end

  -- Land on platform tops (only when falling onto them).
  for _, plat in ipairs(State.Platforms) do
    if p.vy >= 0 then
      local feet = p.y + p.h
      if prev_feet <= plat.y and feet >= plat.y
          and p.x + p.w > plat.x and p.x < plat.x + plat.w then
        p.y = plat.y - p.h
        p.vy = 0
        p.on_ground = true
      end
    end
  end

  if p.on_ground and was_airborne then
    sfx_land()
    bump("land")
    p.land_frames = 6 -- show the landing sprite for a few frames
  end

  -- Landing sprite: index 2 briefly after a landing, else index 1.
  if p.land_frames > 0 then
    p.land_frames -= 1
    p.sprite_index = 2
  else
    p.sprite_index = 1
  end

  -- Collect coins.
  for _, c in ipairs(State.Coins) do
    if not c.taken and overlaps(p.x, p.y, p.w, p.h, { x = c.x - c.r, y = c.y - c.r, w = c.r * 2, h = c.r * 2 }) then
      c.taken = true
      State.Score += 1
      sfx_coin()
      bump("coin")
    end
  end
end

-- A little mixer panel, top-right: one row per instrument. Each row is a
-- label, a pulsing dot, and a bar whose length tracks the meter's level.
local function draw_meters()
  local bar_w = 46
  local x = neko.GAME_W - bar_w - 56
  local y = 6
  for _, m in ipairs(METERS) do
    local level = State.meters[m.key]
    local lit = level > 0.05
    local color = lit and m.color or gfx.COLOR_DARK_GRAY
    -- Label (brightens when active), a dot that grows with the level, and a
    -- track with a fill proportional to the level.
    gfx.text(m.label, x - 32, y - 4, color)
    gfx.circ_fill(x - 4, y + 2, 1 + level * 2, color)
    gfx.rect(x, y, bar_w, 5, gfx.COLOR_DARK_GRAY)
    if lit then
      gfx.rect_fill(x, y, math.floor(bar_w * level), 5, m.color)
    end
    -- Notes sounding now, shown after the bar: pad shows its chord, bass its note.
    local row_notes
    if m.key == "pad" then
      local pad_steps = #PAD_CHORDS * PAD_CHORD_STEPS
      row_notes = PAD_CHORDS[math.floor((song_step() % pad_steps) / PAD_CHORD_STEPS) + 1]
    elseif m.key == "bass" then
      row_notes = { BASS_NOTE_NAMES[song_step() % #BASS_NOTE_NAMES + 1] }
    end
    if row_notes then
      gfx.text(join(row_notes, " "), x + bar_w + 6, y - 4, color)
    end
    y += 11
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  local g = State.Ground
  gfx.rect_fill(g.x, g.y, g.w, g.h, gfx.COLOR_BROWN)

  for _, plat in ipairs(State.Platforms) do
    gfx.rect_fill(plat.x, plat.y, plat.w, plat.h, gfx.COLOR_LIGHT_GRAY)
  end

  for _, c in ipairs(State.Coins) do
    if not c.taken then
      gfx.circ_fill(c.x, c.y, c.r, gfx.COLOR_YELLOW)
      gfx.circ(c.x, c.y, c.r, gfx.COLOR_ORANGE)
    end
  end

  local p = State.Player
  gfx.spr(p.sprite_index, p.x, p.y)

  gfx.text("score: " .. State.Score, 6, 6, gfx.COLOR_WHITE)
  gfx.text("WASD: move   J: jump", 6, neko.GAME_H - 12, gfx.COLOR_WHITE)

  draw_meters()
end

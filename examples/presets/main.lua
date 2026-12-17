-- Presets example: every factory preset, by its file name. The files in
-- instruments/ are the engine's factory presets, their only copy: the
-- instrument editor's preset picker lists them, and its New copies one into
-- your project as `<name>_1`.
--
-- Open them with `nekomata tools examples/presets`; a saved edit plays here
-- at the next live reload.
--
--   UP / DOWN    : pick a preset
--   BTN1 (J / A) : play it at its own pitch
--   BTN2 (K / B) : play it at middle C
--   BTN3 (L / Y) : play the next genre demo (patterns/), then stop

-- Every file in instruments/, in the picker's order: by category, then by
-- name. A new preset file goes here too.
PRESETS = {
  "drums_analog_hat",
  "drums_analog_hat_open",
  "drums_analog_kick",
  "drums_analog_snare",
  "drums_clap",
  "drums_click_kick",
  "drums_concert_bass_drum",
  "drums_crash_bright",
  "drums_fm_kick",
  "drums_grain_hat",
  "drums_hat_open",
  "drums_hat_tight",
  "drums_kick_beater",
  "drums_noise_hat",
  "drums_shaker",
  "drums_snappy_snare",
  "drums_snare_room",
  "drums_soft_kick",
  "drums_tom_floor",
  "drums_wood_tap",
  "bass_acid",
  "bass_acid_squelch",
  "bass_contrabass",
  "bass_finger",
  "bass_fold",
  "bass_fold_swell",
  "bass_pick",
  "bass_pizzicato",
  "bass_soft_round",
  "bass_sub",
  "bass_sub_chip",
  "lead_air_whistle",
  "lead_drive",
  "lead_glass_pd",
  "lead_hollow_pulse",
  "lead_power_chord",
  "lead_supersaw",
  "lead_sync",
  "lead_sync_scream",
  "lead_violin",
  "keys_bell",
  "keys_epiano",
  "keys_epiano_soft",
  "keys_organ_church",
  "keys_organ_drawbar",
  "pad_bell_glass",
  "pad_chord",
  "pad_drone",
  "pad_drone_dark",
  "pad_glass",
  "pad_rain",
  "pad_shimmer",
  "pad_strings_section",
  "pad_supersaw",
  "pad_terrain",
  "pad_warm",
  "pad_wind",
  "pluck_chip",
  "pluck_fm_arp",
  "pluck_glass",
  "pluck_mallet",
  "pluck_palm_mute",
  "pluck_saw",
  "pluck_wavetable",
  "orch_brass_section",
  "orch_clarinet",
  "orch_flute",
  "orch_harp",
  "orch_horn",
  "orch_oboe",
  "orch_reverse_crash",
  "orch_string_choir",
  "orch_strings_staccato",
  "orch_timpani",
  "fx_blip",
  "fx_coin",
  "fx_explosion",
  "fx_hit",
  "fx_jump",
  "fx_laser",
  "fx_powerup",
  "voice_aah",
  "voice_choir",
  "voice_formant_pad",
  "voice_robot",
  "voice_talk",
}

local MIDDLE_C = 261.63
local ROW_H = 10
local TOP = 20

local instruments = {}
for i, name in ipairs(PRESETS) do
  instruments[i] = require("instruments." .. name)
end

-- Plays preset `i`, at `freq` if given, and returns its voice.
function Play(i, freq)
  local instrument = instruments[i]
  if freq then
    local at = {}
    for k, v in pairs(instrument) do at[k] = v end
    at.freq = freq
    instrument = at
  end
  return synth.sfx(instrument)
end

-- One short demo per genre in patterns/, made only of factory presets.
DEMOS = {
  { name = "rock", song = require("patterns.rock") },
  { name = "symphonic", song = require("patterns.symphonic") },
  { name = "electro", song = require("patterns.electro") },
  { name = "ambient", song = require("patterns.ambient") },
}

-- Plays demo `i` alone, stopping the one playing, and returns its handle.
function PlayDemo(i)
  if Demo then pattern.stop(Demo) end
  local song = DEMOS[i].song
  Demo = pattern.compile(song.tracks, song.opts)
  pattern.play(Demo)
  return Demo
end

function _config()
  return {
    name = "Presets -- the factory presets",
    touch_buttons = { input.UP, input.DOWN, input.BTN1, input.BTN2, input.BTN3 },
  }
end

function _init()
  State = { at = 1, scroll = 0, demo = #DEMOS + 1 }
end

function _update()
  local n = #PRESETS
  if input.pressed(input.DOWN) then State.at = State.at % n + 1 end
  if input.pressed(input.UP) then State.at = (State.at - 2) % n + 1 end
  if input.pressed(input.BTN1) then Play(State.at) end
  if input.pressed(input.BTN2) then Play(State.at, MIDDLE_C) end
  if input.pressed(input.BTN3) then
    -- The next demo, or silence after the last.
    State.demo = State.demo % (#DEMOS + 1) + 1
    if State.demo <= #DEMOS then
      PlayDemo(State.demo)
    elseif Demo then
      pattern.stop(Demo)
      Demo = nil
    end
  end

  -- Keep the picked row on screen.
  local rows = math.floor((neko.GAME_H - TOP - 16) / ROW_H)
  if State.at <= State.scroll then State.scroll = State.at - 1 end
  if State.at > State.scroll + rows then State.scroll = State.at - rows end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.text("factory presets: instruments/<name>.lua", 8, 6, gfx.COLOR_WHITE)
  local rows = math.floor((neko.GAME_H - TOP - 16) / ROW_H)
  for row = 1, rows do
    local i = State.scroll + row
    local name = PRESETS[i]
    if not name then break end
    local y = TOP + (row - 1) * ROW_H
    local color = gfx.COLOR_LIGHT_GRAY
    if i == State.at then
      gfx.rect_fill(4, y - 1, neko.GAME_W - 8, ROW_H, gfx.COLOR_DARK_PURPLE)
      color = gfx.COLOR_YELLOW
    end
    gfx.text(name .. ".lua", 8, y, color)
  end
  gfx.text("UP/DOWN pick  BTN1 play  BTN2 at C4  BTN3 demo", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

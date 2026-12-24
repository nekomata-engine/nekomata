-- Presets example: every factory preset, by its file name. The files in
-- instruments/ are the engine's factory presets, their only copy: the
-- instrument editor's factory preset picker lists them, and its New copies
-- one into your project as `<name>_1`.
--
-- Open them with `nekomata tools examples/presets`; a saved edit plays here
-- at the next live reload.
--
--   UP / DOWN    : pick a preset
--   BTN1 (J / A) : play it at its own pitch
--   BTN2 (K / B) : stop every sound and the demo
--   BTN3 (L / Y) : stop what plays, then play the next genre demo
--                  (songs/); after the last, stop

-- Every file in instruments/, in the picker's order: by category, then by
-- name. A new preset file goes here too. Global, like `Demos`, `Play`,
-- `PlayDemo` and `StopAll` below, so the engine's tests can check the list against the
-- factory presets and play each one.
Presets = {
  "drums_analog_hat",
  "drums_analog_hat_open",
  "drums_analog_kick",
  "drums_analog_snare",
  "drums_analog_snare_bright",
  "drums_analog_snare_full",
  "drums_clap",
  "drums_clap_dark",
  "drums_click_kick",
  "drums_concert_bass_drum",
  "drums_crack_snare",
  "drums_crash_bright",
  "drums_crushed_snare",
  "drums_deep_kick",
  "drums_driven_kick",
  "drums_dry_kick",
  "drums_dry_snare",
  "drums_fm_kick",
  "drums_grain_hat",
  "drums_hat_open",
  "drums_hat_tight",
  "drums_kick_beater",
  "drums_noise_hat",
  "drums_punch_snare",
  "drums_ride_bell",
  "drums_ride_wash",
  "drums_sampled_crash",
  "drums_sampled_hat",
  "drums_sampled_hat_open",
  "drums_shaker",
  "drums_snap_kick",
  "drums_snappy_snare",
  "drums_snare_room",
  "drums_soft_kick",
  "drums_sweep_kick",
  "drums_tight_kick",
  "drums_tom_floor",
  "drums_wood_tap",
  "bass_acid",
  "bass_acid_squelch",
  "bass_contrabass",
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
  "fx_alarm",
  "fx_blip",
  "fx_bounce",
  "fx_bubble",
  "fx_cancel",
  "fx_charge",
  "fx_clang",
  "fx_coin",
  "fx_confirm",
  "fx_crate_break",
  "fx_dash",
  "fx_door",
  "fx_double_jump",
  "fx_enemy_defeat",
  "fx_engine",
  "fx_error",
  "fx_explosion",
  "fx_explosion_big",
  "fx_explosion_small",
  "fx_extra_life",
  "fx_fire",
  "fx_fireball",
  "fx_footstep",
  "fx_footstep_gravel",
  "fx_freeze",
  "fx_game_over",
  "fx_gem",
  "fx_glass_break",
  "fx_gunshot",
  "fx_heal",
  "fx_hit",
  "fx_hurt",
  "fx_jump",
  "fx_land",
  "fx_laser",
  "fx_level_up",
  "fx_notify",
  "fx_powerdown",
  "fx_powerup",
  "fx_punch",
  "fx_secret",
  "fx_select",
  "fx_shoot",
  "fx_spell",
  "fx_splash",
  "fx_swing",
  "fx_switch",
  "fx_teleport",
  "fx_text",
  "fx_thunder",
  "fx_zap",
  "voice_aah",
  "voice_choir",
  "voice_formant_pad",
  "voice_robot",
  "voice_talk",
}

local ROW_H = 10
local TOP = 20

local instruments = {}
for i, name in ipairs(Presets) do
  instruments[i] = require("instruments." .. name)
end

-- Plays preset `i` at its own pitch and returns its voice.
function Play(i)
  return synth.sfx(instruments[i])
end

-- One short demo per genre in songs/, made only of factory presets.
Demos = {
  { name = "rock", song = require("songs.rock") },
  { name = "symphonic", song = require("songs.symphonic") },
  { name = "electro", song = require("songs.electro") },
  { name = "ambient", song = require("songs.ambient") },
}

-- Each demo's length in steps, for the progress bar: its longest phrase,
-- and the track (from 0) that plays it. Each song is one row of
-- one-phrase chains.
for _, demo in ipairs(Demos) do
  demo.steps, demo.track = 1, 0
  for t, chain in ipairs(demo.song.rows[1]) do
    local phrase = demo.song.phrases[demo.song.chains[chain][1]]
    if #phrase.steps > demo.steps then demo.steps, demo.track = #phrase.steps, t - 1 end
  end
end

-- Stops the demo playing, if one is.
local function stop_demo()
  if State.playing then song.stop(State.playing) end
  State.playing = nil
end

-- Plays demo `i` alone and returns its handle. Everything playing stops
-- first: the demo before it and any preset still sounding. Stopping
-- releases notes, so a long pad tail can still fade under the new demo.
function PlayDemo(i)
  stop_demo()
  synth.stop_all()
  State.demo = i
  State.playing = song.compile(Demos[i].song)
  song.play(State.playing)
  return State.playing
end

-- Stops every sound: held presets, ringing ones and the demo. The demo
-- button then starts again from the first demo.
function StopAll()
  stop_demo()
  synth.stop_all()
  State.demo = #Demos + 1
end

-- How many preset rows fit on the screen.
local function visible_rows()
  return math.floor((neko.GAME_H - TOP - 30) / ROW_H)
end

function _config()
  return {
    name = "Presets -- the factory presets",
    touch_buttons = { input.UP, input.DOWN, input.BTN1, input.BTN2, input.BTN3 },
  }
end

function _init()
  -- at: the picked preset; scroll: the rows above the screen; demo: the
  -- demo last started (past the last: none); playing: its song handle.
  State = { at = 1, scroll = 0, demo = #Demos + 1, playing = nil }
end

function _update()
  local n = #Presets
  if input.pressed(input.DOWN) then State.at = State.at % n + 1 end
  if input.pressed(input.UP) then State.at = (State.at - 2) % n + 1 end
  if input.pressed(input.BTN1) then Play(State.at) end
  if input.pressed(input.BTN2) then StopAll() end
  if input.pressed(input.BTN3) then
    -- The next demo, or silence after the last.
    State.demo = State.demo % (#Demos + 1) + 1
    if State.demo <= #Demos then
      PlayDemo(State.demo)
    else
      stop_demo()
    end
  end

  -- Keep the picked row on screen.
  local rows = visible_rows()
  if State.at <= State.scroll then State.scroll = State.at - 1 end
  if State.at > State.scroll + rows then State.scroll = State.at - rows end
end

-- The demo line at `y`: which demo plays, and how far through it is.
local function draw_demo(y)
  if not State.playing then
    gfx.text("demo: none", 8, y, gfx.COLOR_DARK_GRAY)
    return
  end
  local demo = Demos[State.demo]
  local label = "demo " .. State.demo .. "/" .. #Demos .. ": " .. demo.name
  gfx.rect_fill(4, y - 2, neko.GAME_W - 8, ROW_H + 1, gfx.COLOR_DARK_GREEN)
  gfx.text(label, 8, y, gfx.COLOR_WHITE)
  -- The bar fills as the demo plays, and the head blinks on each beat.
  local _, _, step = song.position(State.playing, demo.track)
  step = step or 0
  local x0, x1 = math.floor(neko.GAME_W / 2), neko.GAME_W - 10
  local head = x0 + math.floor((x1 - x0) * (step + 1) / demo.steps)
  gfx.rect(x0, y, x1 - x0, 6, gfx.COLOR_LIGHT_GRAY)
  gfx.rect_fill(x0, y, head - x0, 6, gfx.COLOR_GREEN)
  if step % 4 == 0 then gfx.rect_fill(head - 2, y - 1, 3, 8, gfx.COLOR_YELLOW) end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.text("factory presets: instruments/<name>.lua", 8, 6, gfx.COLOR_WHITE)
  for row = 1, visible_rows() do
    local i = State.scroll + row
    local name = Presets[i]
    if not name then break end
    local y = TOP + (row - 1) * ROW_H
    local color = gfx.COLOR_LIGHT_GRAY
    if i == State.at then
      gfx.rect_fill(4, y - 1, neko.GAME_W - 8, ROW_H, gfx.COLOR_DARK_PURPLE)
      color = gfx.COLOR_YELLOW
    end
    gfx.text(name .. ".lua", 8, y, color)
  end
  draw_demo(neko.GAME_H - 27)
  gfx.text("UP/DOWN pick  BTN1 play  BTN2 stop  BTN3 demo", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end

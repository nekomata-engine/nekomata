-- Sound effects from .wav files. Each file under sfx/ is played by an
-- instrument with a sample part (instruments/jump.lua names sfx/jump.wav),
-- started with synth.sfx. synth.sfx returns a voice id: keep the ids you
-- want to stop or check later.

local JUMP = require("instruments.jump")
local EXPLOSION = require("instruments.explosion")

function _config()
  return { name = "Sound" }
end

function _init()
  State = {
    -- A quiet synth pad on the music bus. Stopping the sound effects below
    -- only touches the ids the game kept, so this keeps playing.
    -- synth.VA as a triangle: its aux output, with timbre and morph at 0.
    drone = synth.music({
      model = synth.VA, timbre = 0, morph = 0, aux = 1,
      freq = 110, volume = 0.26, shape = synth.ADSR,
    }),
    -- The last explosion's id, to stop it or show whether it plays.
    explosion = nil,
    -- Every sound effect started, to stop them all at once.
    voices = {},
  }
end

-- Starts `instrument` and keeps its id.
local function play(instrument)
  local id = synth.sfx(instrument)
  table.insert(State.voices, id)
  return id
end

-- The jump sample `semitones` above (or below) its recorded pitch: the
-- instrument file with its part's transpose laid over it.
local function jump_at(semitones)
  return setmetatable({ transpose = semitones }, { __index = JUMP })
end

-- A random pitch from `lo` to `hi` semitones.
local function random_semitones(lo, hi)
  return lo + math.random() * (hi - lo)
end

function _update(dt)
  if input.pressed(input.BTN1) then
    play(JUMP)
  end
  if input.pressed(input.BTN2) then
    State.explosion = play(EXPLOSION)
  end
  if input.pressed(input.BTN3) then
    play(jump_at(random_semitones(-4, 5)))
  end
  if input.held(input.UP) then
    play(jump_at(random_semitones(-9, 7)))
  end
  if input.pressed(input.LEFT) then
    for _ = 1, 6 do
      play(jump_at(random_semitones(-2, 3)))
    end
  end
  -- Stop a single sound mid-playback (explosion is the longest sample).
  if input.pressed(input.RIGHT) and State.explosion then
    synth.stop(State.explosion)
  end
  -- Stop every sound effect the game started, by its id.
  if input.pressed(input.DOWN) then
    for _, id in ipairs(State.voices) do
      synth.stop(id)
    end
  end
  -- Forget the ids of sounds that have ended.
  for i = #State.voices, 1, -1 do
    if not synth.is_playing(State.voices[i]) then
      table.remove(State.voices, i)
    end
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  local btn1 = input.mapping_for(input.BTN1) or "BTN1"
  local btn2 = input.mapping_for(input.BTN2) or "BTN2"
  local btn3 = input.mapping_for(input.BTN3) or "BTN3"
  local up = input.mapping_for(input.UP) or "UP"
  local down = input.mapping_for(input.DOWN) or "DOWN"
  local left = input.mapping_for(input.LEFT) or "LEFT"
  local right = input.mapping_for(input.RIGHT) or "RIGHT"
  gfx.text("Press " .. btn1 .. " for jump.wav", 20, 14, gfx.COLOR_WHITE)
  gfx.text("Press " .. btn2 .. " for explosion.wav", 20, 34, gfx.COLOR_WHITE)
  gfx.text("Press " .. btn3 .. " for jump.wav with random pitch", 20, 54, gfx.COLOR_WHITE)
  gfx.text("Hold " .. up .. " to layer jump w/ random pitch", 20, 74, gfx.COLOR_YELLOW)
  gfx.text("Tap " .. left .. " for a 6-shot burst", 20, 94, gfx.COLOR_YELLOW)
  gfx.text("Press " .. right .. " to stop explosion.wav", 20, 114, gfx.COLOR_GREEN)
  gfx.text("Press " .. down .. " to stop all sfx (not the pad)", 20, 134, gfx.COLOR_GREEN)

  -- Live playback state via synth.is_playing.
  local playing = State.explosion ~= nil and synth.is_playing(State.explosion)
  local status = playing and "playing" or "idle"
  local color = playing and gfx.COLOR_GREEN or gfx.COLOR_DARK_GRAY
  gfx.text("explosion.wav: " .. status, 20, 158, color)
  gfx.text(#State.voices .. " sound(s) playing", 20, 178, gfx.COLOR_DARK_GRAY)
end

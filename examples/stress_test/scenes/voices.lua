-- One unit of load: a held synth voice, on the default VA instrument and
-- feeding no send. The engine plays 32 voices at most, so 32 is the cap.
--
-- Exactly: voice i plays a steady i * 55 Hz at a volume of 1/32. Its level
-- envelope is an ADSR with a full sustain, so it sounds until it is stopped,
-- and everything else is as an instrument has it when nothing is set. A voice
-- starts when the load grows to include it and keeps sounding from step to
-- step. Nothing is done for it per frame, and nothing is drawn: all its work
-- is the engine's mixing.
--
-- On desktop and Android the sound is mixed on a thread of its own, so this
-- scene probably reaches its cap there. In the web build it shares the page's
-- main thread with the game.

local resize = require("resize")

local MAX_VOICES = 32 -- the engine's voice limit
local BASE_FREQ = 55 -- Hz

local Voices = {
  name = "Voices",
  unit = "voices",
  start_load = 4,
  cap = MAX_VOICES,
}

function Voices.enter(data)
  data.voices = {} -- the id of each voice held
end

function Voices.set_load(data, load)
  local voices = data.voices
  for i = load + 1, #voices do
    synth.stop(voices[i])
  end
  resize(voices, load, function(i)
    return synth.sfx({ freq = i * BASE_FREQ, volume = 1 / MAX_VOICES, shape = synth.ADSR })
  end)
end

function Voices.update() end

function Voices.draw() end

function Voices.exit(data)
  Voices.set_load(data, 0)
end

return Voices

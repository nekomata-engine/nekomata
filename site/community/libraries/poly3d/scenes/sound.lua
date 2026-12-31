-- What the scenes share: their music, and sounds that go on for as long as
-- something does. An instrument is a file in instruments/, a song one in songs/.

local Sound = {}

local playing -- the State.music that was started. A live reload stops the songs and clears this
local handle  -- of its song

-- For a scene that starts: silence, and then its music.
function Sound.start(music)
  synth.stop_all()
  song.stop_all()
  State.music, State.row = music, 0
  State.held = {} -- the voices that go on, by the instrument's name
  playing = nil
end

-- Goes on with another song, or with nil for none.
---@param row? integer
function Sound.set_music(music, row)
  if handle then song.stop(handle) end
  State.music, State.row = music, row or 0
  playing, handle = nil, nil
end

-- Call it each frame: it starts the music that State names.
function Sound.update()
  if playing == State.music then return end
  playing = State.music
  handle = playing and song.compile(require("songs." .. playing))
  if handle then song.play(handle, State.row) end
end

-- Plays an instrument once. `pan` goes from -1, on the left, to 1.
---@param volume? number
---@param pan? number
---@param freq? number
function Sound.play(name, volume, pan, freq)
  local id = synth.sfx(require("instruments." .. name))
  synth.set_volume(id, volume or 1)
  synth.set_pan(id, util.clamp(pan or 0, -1, 1))
  if freq then synth.set_freq(id, freq) end
end

-- Plays an instrument that sounds until it's stopped. Call it each frame: it
-- starts the sound once, and changes it after that. A volume of 0 stops it.
---@param pan? number
---@param freq? number
function Sound.hold(name, volume, pan, freq)
  local id = State.held[name]
  if volume <= 0 then
    if id then synth.stop(id) end
    State.held[name] = nil
    return
  end
  if not id or not synth.is_playing(id) then
    id = synth.sfx(require("instruments." .. name))
    State.held[name] = id
  end
  synth.set_volume(id, volume)
  synth.set_pan(id, util.clamp(pan or 0, -1, 1))
  if freq then synth.set_freq(id, freq) end
end

return Sound

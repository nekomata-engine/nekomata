-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.93,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.76,
      pin = 330,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 50, hold = 520, decay = 50 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 16, attack = 600, hold = synth.FOREVER, decay = 0 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 22, dest = synth.LEVEL, amount = 0.6 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.5,
      timbre = 0.75,
      morph = 0.35,
      pin = 80,
      delay = 620,
      amp = 1.4,
      aux = 0,
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1300,
  volume = 0.7,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.72,
      timbre = 1,
      morph = 0.12,
      pin = 1300,
      amp = 2,
      aux = 1,
      mods = {
        { lfo = synth.LFO_RAMP_DOWN, rate = 115, dest = synth.LEVEL, amount = 1 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 115, dest = synth.LEVEL, amount = 1 },
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 25, decay = 1 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.72,
      timbre = 1,
      morph = 0.12,
      pin = 1200,
      delay = 26,
      amp = 2,
      aux = 1,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 150 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1100,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.72,
      timbre = 1,
      morph = 0.1,
      pin = 1100,
      amp = 1.45,
      aux = 1,
      mods = {
        { lfo = synth.LFO_SQUARE, rate = 100, dest = synth.LEVEL, amount = 1 },
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 28, decay = 8 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.72,
      timbre = 1,
      morph = 0.15,
      pin = 1000,
      delay = 28,
      amp = 1.1,
      aux = 1,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 300 },
      },
    },
  },
}

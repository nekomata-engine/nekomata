-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1200,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.35,
      pin = 1200,
      amp = 1.45,
      aux = 0,
      mods = {
        { lfo = synth.LFO_SQUARE, rate = 90, dest = synth.LEVEL, amount = 1 },
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 25, decay = 10 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.35,
      pin = 1200,
      delay = 25,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 160 },
      },
    },
  },
}

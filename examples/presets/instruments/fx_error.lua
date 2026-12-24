-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 0.65,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 1,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 205, decay = 10 },
        { lfo = synth.LFO_SQUARE, rate = 7, dest = synth.LEVEL, amount = 1 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0,
      morph = 0,
      transpose = 1,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 205, decay = 10 },
        { lfo = synth.LFO_SQUARE, rate = 7, dest = synth.LEVEL, amount = 1 },
      },
    },
  },
}

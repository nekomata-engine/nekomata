-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 987.77,
  volume = 0.49,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.648,
      timbre = 0.4,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 20, decay = 350 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 60, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.648,
      timbre = 0.4,
      morph = 0.5,
      transpose = 7,
      delay = 120,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 20, decay = 600 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 60, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

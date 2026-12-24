-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 987.77,
  volume = 0.42,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 25, hold = 340, decay = 420 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 105, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -2, attack = 0, hold = 210, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 315, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.648,
      timbre = 0.25,
      morph = 0.5,
      transpose = 12,
      delay = 52,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 25, hold = 340, decay = 420 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 105, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -2, attack = 0, hold = 210, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 315, decay = 0 },
      },
    },
  },
}

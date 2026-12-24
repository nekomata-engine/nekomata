-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1046.5,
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
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 10, hold = 300, decay = 400 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 90, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 180, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 270, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.648,
      timbre = 0.25,
      morph = 0.5,
      transpose = 12,
      delay = 45,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 10, hold = 300, decay = 400 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 90, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 180, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 270, decay = 0 },
      },
    },
  },
}

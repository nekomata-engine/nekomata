-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1046.5,
  volume = 0.67,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.4,
      morph = 1,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 600, decay = 350 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 90, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 180, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 270, decay = 0 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 1,
      transpose = -5,
      amp = 0.7,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 600, decay = 350 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 90, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 180, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 270, decay = 0 },
      },
    },
  },
}

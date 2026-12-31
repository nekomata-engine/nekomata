-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1174.66,
  volume = 0.594,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.3,
      morph = 1,
      transpose = -4,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 290, decay = 10 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 75, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 150, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 225, decay = 0 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.3,
      morph = 1,
      delay = 300,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 260, decay = 280 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 75, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 150, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 225, decay = 0 },
      },
    },
  },
}

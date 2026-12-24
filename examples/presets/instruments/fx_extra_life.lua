-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1046.5,
  volume = 0.91,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.4,
      morph = 1,
      transpose = -5,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 270, decay = 10 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -7, attack = 0, hold = 70, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 3, attack = 0, hold = 140, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 210, decay = 0 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.4,
      morph = 1,
      delay = 280,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 250, decay = 250 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -2, attack = 0, hold = 70, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -1, attack = 0, hold = 140, decay = 0 },
      },
    },
  },
}

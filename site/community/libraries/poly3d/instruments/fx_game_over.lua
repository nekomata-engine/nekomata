-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 0.423,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.35,
      morph = 1,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 950, decay = 700 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 220, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 440, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 3, attack = 0, hold = 660, decay = 0 },
      },
    },
    {
      model = synth.CHIPTUNE,
      harmonics = 0,
      timbre = 0.5,
      morph = 0.5,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 950, decay = 700 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 220, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 0, hold = 440, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 3, attack = 0, hold = 660, decay = 0 },
      },
    },
  },
}

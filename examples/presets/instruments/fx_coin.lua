-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 988,
  volume = 0.7,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 1,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 160 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 1,
      transpose = 5,
      delay = 60,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 160 },
      },
    },
  },
}

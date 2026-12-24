-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 0.52,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 35, decay = 45 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 14, attack = 90, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0,
      morph = 0.5,
      transpose = 5,
      delay = 110,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 35, decay = 45 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 14, attack = 90, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

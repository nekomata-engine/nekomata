-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1244.5,
  volume = 0.53,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.336,
      timbre = 0.7,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 700 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.45, attack = 350, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.594,
      timbre = 0.6,
      morph = 0.5,
      transpose = 6,
      detune = 30,
      amp = 0.7,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 350 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.4, attack = 200, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

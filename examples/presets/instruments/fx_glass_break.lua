-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 0.88,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.7,
      timbre = 0.85,
      morph = 0.88,
      pin = 4200,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 60, decay = 500 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.594,
      timbre = 0.75,
      morph = 0.5,
      pin = 2300,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 260 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.4, attack = 150, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

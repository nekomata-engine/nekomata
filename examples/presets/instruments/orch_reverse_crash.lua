-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.85,
      timbre = 1,
      morph = 0.35,
      amp = 2.5,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1500, hold = 0, decay = 25 },
        { shape = synth.AHD, dest = synth.HARMONICS, amount = -0.25, attack = 1500, hold = 0, decay = 25 },
      },
    },
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.9,
      morph = 0.75,
      pin = 6000,
      amp = 1.25,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1500, hold = 0, decay = 25 },
      },
    },
  },
}

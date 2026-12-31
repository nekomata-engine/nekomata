-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.4,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.85,
      morph = 0.65,
      pin = 2500,
      amp = 1.55,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 15, hold = 25, decay = 90 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.2,
      pin = 1800,
      amp = 0.62,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 15, hold = 15, decay = 80 },
      },
    },
  },
}

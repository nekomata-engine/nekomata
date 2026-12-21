-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  reverb = 0.25,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.6,
      timbre = 1,
      morph = 0.1,
      pin = 1500,
      amp = 1.15,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1500, hold = 0, decay = 25 },
        { shape = synth.AHD, dest = synth.HARMONICS, amount = 0.35, attack = 1500, hold = 0, decay = 25 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.75,
      timbre = 1,
      morph = 0.3,
      pin = 5000,
      amp = 0.58,
      aux = 1,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1500, hold = 0, decay = 25 },
      },
    },
  },
}

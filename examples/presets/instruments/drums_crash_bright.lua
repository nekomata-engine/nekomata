-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 400,
  volume = 1,
  parts = {
    {
      model = synth.HI_HAT,
      harmonics = 0.4,
      timbre = 0.45,
      morph = 0.9,
      pin = 400,
      amp = 1.6,
      aux = 1,
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.9,
      timbre = 0.9,
      morph = 0.3,
      pin = 6000,
      amp = 0.64,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 1400 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1600,
  volume = 0.19,
  parts = {
    {
      model = synth.HI_HAT,
      harmonics = 0.9,
      timbre = 0.85,
      morph = 0.95,
      pin = 1600,
      amp = 1.4,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.85,
      timbre = 1,
      morph = 0.05,
      pin = 900,
      amp = 0.55,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 2500 },
      },
    },
  },
}

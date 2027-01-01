-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 185,
  volume = 1,
  parts = {
    {
      model = synth.SNARE,
      harmonics = 0.65,
      timbre = 0.45,
      morph = 0.4,
      pin = 185,
      amp = 1.3,
      aux = 0.5,
      degrade = 0.1667,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 0.95,
      morph = 0.2,
      pin = 3000,
      amp = 0.91,
      aux = 0,
      degrade = 0.1667,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 90 },
      },
    },
  },
}

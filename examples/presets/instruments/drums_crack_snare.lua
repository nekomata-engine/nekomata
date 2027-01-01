-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 215,
  volume = 1,
  parts = {
    {
      model = synth.SNARE,
      harmonics = 0.65,
      timbre = 0.8,
      morph = 0.4,
      pin = 215,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.8,
      timbre = 0.95,
      morph = 0.2,
      pin = 5000,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 120 },
      },
    },
  },
}

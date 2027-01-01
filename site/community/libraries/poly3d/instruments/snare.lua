-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 190,
  volume = 0.26,
  parts = {
    {
      model = synth.SNARE,
      harmonics = 0.75,
      timbre = 0.65,
      morph = 0.4,
      pin = 190,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.8,
      timbre = 0.95,
      morph = 0.2,
      pin = 5500,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 110 },
      },
    },
  },
}

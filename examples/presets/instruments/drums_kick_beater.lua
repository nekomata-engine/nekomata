-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 55,
  volume = 0.68,
  parts = {
    {
      model = synth.BASS_DRUM,
      harmonics = 0.3,
      timbre = 0.55,
      morph = 0.3,
      pin = 55,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 0.9,
      morph = 0.3,
      pin = 3000,
      amp = 0.25,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 12 },
      },
    },
  },
}

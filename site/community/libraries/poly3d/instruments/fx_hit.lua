-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.63,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.2,
      timbre = 0.6,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 4, hold = 0, decay = 90 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.7,
      timbre = 0.5,
      morph = 0.2,
      pin = 70,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 62,
  volume = 0.8,
  parts = {
    {
      model = synth.BASS_DRUM,
      harmonics = 0.25,
      timbre = 0.5,
      morph = 0.3,
      pin = 62,
      amp = 1,
      aux = 1,
      degrade = 0.1667,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 0.9,
      morph = 0.3,
      pin = 1800,
      amp = 0.35,
      aux = 0,
      degrade = 0.1667,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 14 },
      },
    },
  },
}

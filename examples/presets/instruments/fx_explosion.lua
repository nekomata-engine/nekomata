-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.9,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.8,
      morph = 0.1,
      pin = 2000,
      filter = synth.LOWPASS,
      cutoff = 0.75,
      resonance = 0.1,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 60, decay = 1200 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.3, attack = 0, hold = 0, decay = 900 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.7,
      timbre = 0.5,
      morph = 0.8,
      pin = 55,
      amp = 0.4,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

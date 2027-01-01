-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.6,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.75,
      morph = 0.1,
      pin = 2400,
      filter = synth.LOWPASS,
      cutoff = 0.8,
      resonance = 0.1,
      amp = 1.02,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 30, decay = 380 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.3, attack = 350, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.6,
      timbre = 0.5,
      morph = 0.4,
      pin = 75,
      amp = 0.51,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

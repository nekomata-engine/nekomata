-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.35,
      timbre = 1,
      morph = 0.05,
      pin = 4500,
      filter = synth.LOWPASS,
      cutoff = 1,
      resonance = 0.1,
      amp = 1.3,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 220 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.4, attack = 200, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.8,
      timbre = 0.6,
      morph = 0.2,
      pin = 80,
      amp = 0.45,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

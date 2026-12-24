-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.6,
      timbre = 1,
      morph = 0,
      pin = 5000,
      amp = 4.72,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 70 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.35,
      timbre = 1,
      morph = 0.1,
      pin = 3500,
      filter = synth.LOWPASS,
      cutoff = 0.95,
      resonance = 0.05,
      amp = 2.12,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 330 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.3, attack = 260, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

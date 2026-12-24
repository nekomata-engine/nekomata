-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.7,
      morph = 0.1,
      pin = 1000,
      filter = synth.LOWPASS,
      cutoff = 0.7,
      resonance = 0.1,
      amp = 1.02,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 3, hold = 150, decay = 2600 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.3, attack = 1500, hold = synth.FOREVER, decay = 0 },
        { lfo = synth.LFO_SINE, rate = 5, dest = synth.LEVEL, amount = 0.6 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.4,
      timbre = 1,
      morph = 0.1,
      pin = 2500,
      amp = 0.82,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 160 },
      },
    },
  },
}

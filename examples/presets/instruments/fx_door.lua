-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.45,
      timbre = 0.75,
      morph = 0.35,
      pin = 1000,
      filter = synth.HIGHPASS,
      cutoff = 0.45,
      resonance = 0,
      amp = 1.04,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 60, hold = 500, decay = 60 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 17, dest = synth.LEVEL, amount = 0.6 },
      },
    },
    {
      model = synth.SNARE,
      harmonics = 0.35,
      timbre = 0.4,
      morph = 0.2,
      pin = 150,
      delay = 640,
      amp = 0.84,
      aux = 0,
    },
  },
}

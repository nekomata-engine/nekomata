-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 0.79,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.62,
      morph = 0.56,
      pin = 4500,
      filter = synth.HIGHPASS,
      cutoff = 0.65,
      resonance = 0,
      amp = 1.1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 150, decay = 0, sustain = 1, release = 300 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.8,
      morph = 0.1,
      pin = 240,
      amp = 0.85,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 300, decay = 0, sustain = 1, release = 400 },
        { lfo = synth.LFO_SINE, rate = 5.7, dest = synth.LEVEL, amount = 0.35 },
        { lfo = synth.LFO_TRIANGLE, rate = 1.3, dest = synth.LEVEL, amount = 0.3 },
      },
    },
  },
}

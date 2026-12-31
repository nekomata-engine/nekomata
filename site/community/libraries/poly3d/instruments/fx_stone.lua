-- The stone gate as it scrapes upwards: it sounds until it's stopped.
return {
  freq = 220,
  volume = 0.8,
  reverb = 0.3,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.15,
      timbre = 0.6,
      morph = 0.2,
      pin = 260,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 120, decay = 0, sustain = 1, release = 150 },
        { lfo = synth.LFO_TRIANGLE, rate = 9, dest = synth.LEVEL, amount = 0.45 },
      },
    },
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.8,
      morph = 0.6,
      pin = 700,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 60, decay = 0, sustain = 1, release = 150 },
      },
    },
  },
}

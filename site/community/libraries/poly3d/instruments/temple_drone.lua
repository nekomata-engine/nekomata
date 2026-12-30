-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 65.41,
  volume = 0.3,
  reverb = 0.3,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.5,
      timbre = 0.18,
      morph = 0.2,
      transpose = 12,
      amp = 1.21,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1500, decay = 500, sustain = 0.9, release = 2500 },
        { lfo = synth.LFO_SINE, rate = 0.07, dest = synth.TIMBRE, amount = 0.05 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.15,
      morph = 0.7,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2500, decay = 500, sustain = 0.9, release = 3000 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 0.48,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.9,
      timbre = 0.45,
      morph = 0.3,
      filter = synth.LOWPASS,
      cutoff = 0.74,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2, decay = 250, sustain = 0.6, release = 60 },
      },
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.9,
      timbre = 0.45,
      morph = 0.3,
      transpose = 7,
      filter = synth.LOWPASS,
      cutoff = 0.74,
      resonance = 0,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2, decay = 250, sustain = 0.6, release = 60 },
      },
    },
  },
}

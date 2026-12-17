-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 82.41,
  volume = 0.29,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.9,
      timbre = 0.4,
      morph = 0.3,
      filter = synth.LOWPASS,
      cutoff = 0.72,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 160 },
      },
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.9,
      timbre = 0.4,
      morph = 0.3,
      transpose = 12,
      detune = 5,
      filter = synth.LOWPASS,
      cutoff = 0.72,
      resonance = 0,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 160 },
      },
    },
  },
}

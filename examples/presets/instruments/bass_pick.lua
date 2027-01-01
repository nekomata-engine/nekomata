-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 55,
  volume = 0.62,
  parts = {
    {
      model = synth.STRING,
      harmonics = 0.2,
      timbre = 0.5,
      morph = 0.5,
      amp = 4.2,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.5,
      timbre = 0.35,
      morph = 0.65,
      amp = 1.4,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 20, decay = 400, sustain = 0.6, release = 80 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.15, attack = 0, hold = 0, decay = 120 },
      },
    },
  },
}

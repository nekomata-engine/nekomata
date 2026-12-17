-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 55,
  volume = 0.7,
  parts = {
    {
      model = synth.STRING,
      harmonics = 0.2,
      timbre = 0.3,
      morph = 0.55,
      amp = 1.3,
      aux = 0,
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.5,
      timbre = 0.25,
      morph = 0.7,
      amp = 1.05,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 3, decay = 400, sustain = 0.6, release = 80 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.15, attack = 0, hold = 0, decay = 120 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 0.56,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.5,
      timbre = 0.3,
      morph = 0.25,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2, decay = 220, sustain = 0.3, release = 40 },
        { shape = synth.DRUM, dest = synth.TIMBRE, amount = 0.2, attack = 1, hold = 0, decay = 70 },
      },
    },
  },
}

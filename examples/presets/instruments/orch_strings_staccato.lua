-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.6,
  reverb = 0.3,
  parts = {
    {
      model = synth.STRING_MACHINE,
      harmonics = 0,
      timbre = 0.75,
      morph = 0.05,
      amp = 2,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 12, hold = 40, decay = 220 },
      },
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.5,
      timbre = 0.45,
      morph = 0.2,
      detune = -6,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 15, hold = 30, decay = 200 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.2, attack = 5, hold = 0, decay = 120 },
      },
    },
  },
}

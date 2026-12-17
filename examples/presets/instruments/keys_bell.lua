-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.36,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.75,
      timbre = 0.7,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1, decay = 4000, sustain = 0, release = 4000 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.5, attack = 1, hold = 0, decay = 2500 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.336,
      timbre = 0.5,
      morph = 0.5,
      detune = 3,
      amp = 0.2,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1, decay = 1200, sustain = 0, release = 1200 },
      },
    },
  },
}

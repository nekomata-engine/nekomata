-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1568,
  volume = 0.89,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.4,
      timbre = 0.75,
      morph = 0.9,
      transpose = 12,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 150, decay = 600 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 600, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.336,
      timbre = 0.5,
      morph = 0.5,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 40, hold = 60, decay = 800 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 5, attack = 500, hold = synth.FOREVER, decay = 0 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 600, hold = synth.FOREVER, decay = 0 },
        { lfo = synth.LFO_SINE, rate = 13, dest = synth.LEVEL, amount = 0.5 },
      },
    },
  },
}

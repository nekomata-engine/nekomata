-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.95,
      morph = 0.85,
      pin = 7500,
      filter = synth.HIGHPASS,
      cutoff = 0.75,
      resonance = 0,
      amp = 1.01,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 120, decay = 380 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.594,
      timbre = 0.75,
      morph = 0.5,
      pin = 4400,
      amp = 0.2,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 60, decay = 260 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.4, attack = 200, hold = synth.FOREVER, decay = 0 },
      },
    },
  },
}

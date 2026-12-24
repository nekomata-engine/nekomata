-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.45,
      timbre = 1,
      morph = 0.1,
      pin = 2000,
      amp = 1.21,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 3, hold = 30, decay = 420 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -12, attack = 350, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.PARTICLE,
      harmonics = 0.5,
      timbre = 0.7,
      morph = 0.85,
      pin = 1100,
      delay = 80,
      amp = 0.97,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 20, hold = 80, decay = 350 },
      },
    },
  },
}

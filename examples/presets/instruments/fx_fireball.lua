-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.45,
      timbre = 0.9,
      morph = 0.3,
      pin = 1300,
      amp = 1.1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 40, hold = 120, decay = 380 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 90, hold = 0, decay = 400 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 26, dest = synth.LEVEL, amount = 0.4 },
      },
    },
    {
      model = synth.PARTICLE,
      harmonics = 0.7,
      timbre = 0.75,
      morph = 0.7,
      pin = 2600,
      amp = 0.55,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 30, hold = 150, decay = 350 },
      },
    },
  },
}

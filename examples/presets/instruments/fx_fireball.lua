-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 0.79,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.3,
      timbre = 0.9,
      morph = 0.2,
      pin = 900,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 3, hold = 480, decay = 400 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 2.2, dest = synth.LEVEL, amount = 0.75 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 16, attack = 0, hold = 454, decay = 0 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -14, attack = 1000, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0.3,
      morph = 0.5,
      pin = 75,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 480, decay = 400 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 2.2, dest = synth.LEVEL, amount = 1 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 2.2, dest = synth.PITCH, amount = 14 },
      },
    },
  },
}

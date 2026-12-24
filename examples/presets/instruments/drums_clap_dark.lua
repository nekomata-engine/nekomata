-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 1200,
  volume = 0.8,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.2,
      pin = 1200,
      amp = 2,
      aux = 0,
      mods = {
        { lfo = synth.LFO_RAMP_DOWN, rate = 100, dest = synth.LEVEL, amount = 1 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 100, dest = synth.LEVEL, amount = 1 },
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 29, decay = 1 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.2,
      pin = 1200,
      delay = 30,
      amp = 2,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 220 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 659.26,
  volume = 0.47,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.648,
      timbre = 0.3,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 10, hold = 250, decay = 350 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 450, hold = synth.FOREVER, decay = 0 },
        { lfo = synth.LFO_RAMP_UP, rate = 14, dest = synth.PITCH, amount = 5 },
      },
    },
    {
      model = synth.PARTICLE,
      harmonics = 0.6,
      timbre = 0.7,
      morph = 0.85,
      transpose = 24,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 60, hold = 250, decay = 450 },
      },
    },
  },
}

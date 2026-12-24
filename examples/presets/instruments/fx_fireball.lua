-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.3,
      timbre = 0.6,
      morph = 0.3,
      pin = 500,
      amp = 1.06,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 40, hold = 120, decay = 380 },
        { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 90, hold = 0, decay = 400 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 26, dest = synth.LEVEL, amount = 0.4 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.8,
      timbre = 0.4,
      morph = 0.4,
      pin = 65,
      amp = 0.42,
      aux = 0,
    },
  },
}

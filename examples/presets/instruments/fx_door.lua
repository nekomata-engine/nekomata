-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 1,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.15,
      timbre = 0.45,
      morph = 0.3,
      pin = 260,
      filter = synth.HIGHPASS,
      cutoff = 0.25,
      resonance = 0,
      amp = 1.44,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 60, hold = 500, decay = 60 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 17, dest = synth.LEVEL, amount = 0.6 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.5,
      timbre = 0.4,
      morph = 0.3,
      pin = 55,
      delay = 640,
      amp = 1.44,
      aux = 0,
    },
  },
}

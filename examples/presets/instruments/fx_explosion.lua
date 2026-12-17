-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 0.26,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.15,
      timbre = 0.25,
      morph = 0.2,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 0, decay = 900 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.2, attack = 0, hold = 0, decay = 700 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.9,
      timbre = 0.5,
      morph = 0.8,
      pin = 40,
      amp = 1,
      aux = 0,
    },
  },
}

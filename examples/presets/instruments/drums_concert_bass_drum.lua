-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 50,
  volume = 1,
  parts = {
    {
      model = synth.BASS_DRUM,
      harmonics = 0.2,
      timbre = 0.15,
      morph = 0.85,
      pin = 48,
      amp = 1,
      aux = 0,
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.2,
      timbre = 0.4,
      morph = 0.2,
      pin = 120,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 2, hold = 0, decay = 250 },
      },
    },
  },
}

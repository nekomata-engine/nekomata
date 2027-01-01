-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 52,
  volume = 0.72,
  parts = {
    {
      model = synth.BASS_DRUM,
      harmonics = 0.45,
      timbre = 0.85,
      morph = 0.45,
      pin = 52,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
        { shape = synth.DRUM, dest = synth.PITCH, amount = 14, attack = 0, hold = 0, decay = 24 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 0.95,
      morph = 0.2,
      pin = 4500,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 10 },
      },
    },
  },
}

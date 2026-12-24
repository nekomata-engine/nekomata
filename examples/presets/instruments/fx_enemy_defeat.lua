-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.91,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.25,
      morph = 1,
      filter = synth.HIGHPASS,
      cutoff = 0.3,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 130, decay = 130 },
        { shape = synth.AHD, dest = synth.PITCH, amount = -28, attack = 260, hold = synth.FOREVER, decay = 0 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.3,
      timbre = 0.8,
      morph = 0.2,
      delay = 130,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 5, hold = 0, decay = 240 },
      },
    },
  },
}

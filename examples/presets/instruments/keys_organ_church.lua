-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 0.8,
  parts = {
    {
      model = synth.ADDITIVE,
      harmonics = 0.2,
      timbre = 0.5,
      morph = 0.15,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 40, decay = 0, sustain = 1, release = 400 },
      },
    },
    {
      model = synth.ADDITIVE,
      harmonics = 0.2,
      timbre = 0.4,
      morph = 0.2,
      transpose = 12,
      detune = 4,
      amp = 0.5,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 80, decay = 0, sustain = 1, release = 600 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.8,
  parts = {
    {
      model = synth.SPEECH,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 0.2,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 20, decay = 200, sustain = 0.9, release = 200 },
        { shape = synth.AHD, dest = synth.MORPH, amount = 0.5, attack = 120, hold = 0, decay = 250 },
      },
    },
    {
      model = synth.FORMANT,
      harmonics = 0.6,
      timbre = 0.5,
      morph = 0.25,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 20, decay = 200, sustain = 0.9, release = 200 },
      },
    },
  },
}

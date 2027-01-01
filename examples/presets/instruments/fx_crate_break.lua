-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.9,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.7,
      timbre = 0.85,
      morph = 0.8,
      pin = 600,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 30, decay = 220 },
      },
    },
    {
      model = synth.SNARE,
      harmonics = 0.5,
      timbre = 0.4,
      morph = 0.15,
      pin = 130,
      amp = 0.8,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

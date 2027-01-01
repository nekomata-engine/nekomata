-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 165,
  volume = 1,
  parts = {
    {
      model = synth.SNARE,
      harmonics = 0.55,
      timbre = 0.45,
      morph = 0.5,
      pin = 165,
      amp = 1.7,
      aux = 0.3,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.SNARE,
      harmonics = 0.6,
      timbre = 0.45,
      morph = 0.7,
      pin = 165,
      delay = 30,
      filter = synth.LOWPASS,
      cutoff = 0.6,
      resonance = 0,
      amp = 0.6,
      aux = 0.3,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

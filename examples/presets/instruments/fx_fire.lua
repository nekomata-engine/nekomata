-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 1,
  parts = {
    {
      model = synth.PARTICLE,
      harmonics = 0.8,
      timbre = 0.6,
      morph = 0.68,
      pin = 1800,
      amp = 1.07,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 200, decay = 0, sustain = 1, release = 400 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.15,
      timbre = 0.6,
      morph = 0.1,
      pin = 300,
      amp = 0.32,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 200, decay = 0, sustain = 1, release = 400 },
        { lfo = synth.LFO_SINE, rate = 3, dest = synth.LEVEL, amount = 0.3 },
      },
    },
  },
}

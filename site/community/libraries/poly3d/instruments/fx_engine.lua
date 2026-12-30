-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 82.41,
  volume = 0.4,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.53,
      timbre = 0.3,
      morph = 0.2,
      filter = synth.BANDPASS,
      cutoff = 0.42,
      resonance = 0.1,
      amp = 1.25,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 80, decay = 0, sustain = 1, release = 200 },
        { lfo = synth.LFO_RAMP_DOWN, rate = 20.6, dest = synth.LEVEL, amount = 0.6 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.6,
      morph = 0.2,
      pin = 250,
      amp = 0.31,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 80, decay = 0, sustain = 1, release = 200 },
      },
    },
  },
}

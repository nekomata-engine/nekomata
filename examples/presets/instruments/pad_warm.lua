-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 0.45,
  reverb = 0.4,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.51,
      timbre = 0.15,
      morph = 0.3,
      detune = -5,
      filter = synth.LOWPASS,
      cutoff = 0.62,
      resonance = 0,
      amp = 1.38,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 600, decay = 500, sustain = 0.8, release = 1500 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.25, dest = synth.TIMBRE, amount = 0.1 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.51,
      timbre = 0.15,
      morph = 0.3,
      detune = 6,
      filter = synth.LOWPASS,
      cutoff = 0.62,
      resonance = 0,
      amp = 1.38,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 600, decay = 500, sustain = 0.8, release = 1500 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.31, dest = synth.TIMBRE, amount = 0.1 },
      },
    },
  },
}

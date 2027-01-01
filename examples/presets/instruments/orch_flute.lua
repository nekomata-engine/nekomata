-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523,
  volume = 0.42,
  reverb = 0.35,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0,
      morph = 0.95,
      filter = synth.LOWPASS,
      cutoff = 0.7,
      resonance = 0.2,
      amp = 1.8,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 70, decay = 100, sustain = 1, release = 120 },
        { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.CUTOFF, amount = 0.04 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.3,
      transpose = 24,
      amp = 0.48,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 70, decay = 100, sustain = 1, release = 120 },
      },
    },
  },
}

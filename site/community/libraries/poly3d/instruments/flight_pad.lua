-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.12,
  reverb = 0.12,
  parts = {
    {
      model = synth.SWARM,
      harmonics = 0.2,
      timbre = 0.5,
      morph = 0.95,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 400, decay = 300, sustain = 0.85, release = 1200 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.2, dest = synth.HARMONICS, amount = 0.05 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.53,
      timbre = 0.5,
      morph = 0,
      detune = -8,
      filter = synth.HIGHPASS,
      cutoff = 0.35,
      resonance = 0,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 400, decay = 300, sustain = 0.85, release = 1200 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 440,
  volume = 0.8,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.7,
      morph = 0,
      filter = synth.LOWPASS,
      cutoff = 0.78,
      resonance = 0.15,
      amp = 1,
      aux = 0.8,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 3, decay = 400, sustain = 0.7, release = 120 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = 0.12, attack = 0, hold = 0, decay = 300 },
        { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.06 },
      },
    },
    {
      model = synth.VA_VCF,
      harmonics = 0.85,
      timbre = 0.4,
      morph = 0.2,
      detune = -3,
      filter = synth.LOWPASS,
      cutoff = 0.76,
      resonance = 0,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 3, decay = 400, sustain = 0.7, release = 120 },
      },
    },
  },
}

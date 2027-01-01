-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.72,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.35,
      morph = 1,
      detune = 4,
      filter = synth.LOWPASS,
      cutoff = 0.7,
      resonance = 0,
      amp = 1.35,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 40, decay = 300, sustain = 0.7, release = 600 },
        { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.08 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.35,
      morph = 1,
      detune = -4,
      filter = synth.LOWPASS,
      cutoff = 0.7,
      resonance = 0,
      amp = 0.81,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 200, decay = 300, sustain = 0.7, release = 900 },
        { lfo = synth.LFO_SINE, rate = 4.3, dest = synth.PITCH, amount = 0.08 },
      },
    },
  },
}

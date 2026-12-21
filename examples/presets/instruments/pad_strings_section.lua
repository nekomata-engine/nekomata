-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.9,
  reverb = 0.4,
  parts = {
    {
      model = synth.STRING_MACHINE,
      harmonics = 0,
      timbre = 0.7,
      morph = 0.1,
      amp = 1.2,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 250, decay = 300, sustain = 0.85, release = 600 },
        { lfo = synth.LFO_SINE, rate = 0.3, dest = synth.TIMBRE, amount = 0.08 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.52,
      timbre = 0,
      morph = 0,
      detune = 7,
      filter = synth.LOWPASS,
      cutoff = 0.65,
      resonance = 0.1,
      amp = 1.2,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 400, decay = 300, sustain = 0.85, release = 600 },
        { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.PITCH, amount = 0.1 },
      },
    },
  },
}

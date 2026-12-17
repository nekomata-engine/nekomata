-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 329.63,
  volume = 0.63,
  parts = {
    {
      model = synth.WAVESHAPING,
      harmonics = 0.7,
      timbre = 0.7,
      morph = 0.6,
      filter = synth.LOWPASS,
      cutoff = 0.76,
      resonance = 0.2,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 4, decay = 300, sustain = 0.75, release = 150 },
        { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.PITCH, amount = 0.06 },
      },
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.6,
      morph = 0,
      detune = 6,
      filter = synth.LOWPASS,
      cutoff = 0.76,
      resonance = 0.2,
      amp = 0.5,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 4, decay = 300, sustain = 0.75, release = 150 },
        { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.PITCH, amount = 0.06 },
      },
    },
  },
}

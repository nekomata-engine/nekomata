-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.14,
  reverb = 0.6,
  parts = {
    {
      model = synth.ADDITIVE,
      harmonics = 0.1,
      timbre = 0,
      morph = 0.6,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 80, decay = 300, sustain = 0.8, release = 600 },
        { lfo = synth.LFO_SINE, rate = 4.5, dest = synth.PITCH, amount = 0.06 },
      },
    },
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.5,
      timbre = 1,
      morph = 0.5,
      transpose = 12,
      amp = 0.2,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 30, decay = 200, sustain = 0.4, release = 400 },
      },
    },
  },
}

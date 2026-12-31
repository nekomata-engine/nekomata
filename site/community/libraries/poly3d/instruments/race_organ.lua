-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 0.16,
  reverb = 0.12,
  parts = {
    {
      model = synth.ADDITIVE,
      harmonics = 0.2,
      timbre = 0.35,
      morph = 0.3,
      amp = 1,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 3, decay = 0, sustain = 1, release = 25 },
        { lfo = synth.LFO_SINE, rate = 6.5, dest = synth.PITCH, amount = 0.08 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0,
      morph = 0.5,
      transpose = 19,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 220 },
      },
    },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.18,
  reverb = 0.12,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.45,
      timbre = 0.25,
      morph = 0.2,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 40, decay = 150, sustain = 0.85, release = 150 },
        { shape = synth.ADSR, dest = synth.TIMBRE, amount = 0.3, attack = 60, decay = 250, sustain = 0.4, release = 150 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.235,
      timbre = 0.35,
      morph = 0.5,
      detune = -5,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 50, decay = 200, sustain = 0.8, release = 150 },
        { shape = synth.ADSR, dest = synth.TIMBRE, amount = 0.35, attack = 50, decay = 200, sustain = 0.8, release = 150 },
      },
    },
  },
}

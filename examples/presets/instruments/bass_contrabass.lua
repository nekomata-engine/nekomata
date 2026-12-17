-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 55,
  volume = 1,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.45,
      timbre = 0.3,
      morph = 0.25,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 90, decay = 250, sustain = 0.8, release = 250 },
        { shape = synth.ADSR, dest = synth.TIMBRE, amount = 0.12, attack = 100, decay = 300, sustain = 0.3, release = 250 },
      },
    },
    {
      model = synth.STRING_MACHINE,
      harmonics = 0,
      timbre = 0.6,
      morph = 0,
      transpose = -12,
      detune = 5,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 150, decay = 300, sustain = 0.8, release = 300 },
      },
    },
  },
}

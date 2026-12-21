-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.5,
  reverb = 0.45,
  delay_send = 0.3,
  parts = {
    {
      model = synth.FM2,
      harmonics = 0.75,
      timbre = 0.2,
      morph = 0.5,
      filter = synth.LOWPASS,
      cutoff = 0.8,
      resonance = 0,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1, decay = 1800, sustain = 0, release = 350 },
        { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.3, attack = 0, hold = 0, decay = 900 },
      },
    },
    {
      model = synth.FM2,
      harmonics = 0.336,
      timbre = 0.3,
      morph = 0.5,
      detune = 3,
      filter = synth.LOWPASS,
      cutoff = 0.8,
      resonance = 0,
      amp = 0.12,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1, decay = 700, sustain = 0, release = 300 },
      },
    },
  },
}

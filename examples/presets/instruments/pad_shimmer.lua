-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 1,
  reverb = 0.6,
  delay_send = 0.3,
  parts = {
    {
      model = synth.CHORDS,
      harmonics = 0.1,
      timbre = 0.4,
      morph = 0.6,
      transpose = 12,
      amp = 0.9,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1000, decay = 500, sustain = 0.8, release = 2000 },
      },
    },
    {
      model = synth.SWARM,
      harmonics = 0.6,
      timbre = 0.6,
      morph = 0.3,
      transpose = 12,
      amp = 0.36,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1500, decay = 500, sustain = 0.8, release = 2500 },
      },
    },
  },
}

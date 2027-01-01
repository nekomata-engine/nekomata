return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0,
  morph = 0.48,
  freq = 440,
  volume = 0.3,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 400, decay = 200, sustain = 0.9, release = 600 },
  },
}

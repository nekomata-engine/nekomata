return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 1,
  freq = 440,
  volume = 1,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 4, hold = 40, decay = 120 },
  },
}

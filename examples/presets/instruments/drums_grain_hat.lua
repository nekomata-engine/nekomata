-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PARTICLE,
  harmonics = 0.5,
  timbre = 0.9,
  morph = 0.7,
  freq = 261.63,
  volume = 1,
  pin = 5000,
  amp = 1.2,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 0, decay = 200 },
  },
}

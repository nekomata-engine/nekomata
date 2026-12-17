-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PARTICLE,
  harmonics = 0.2,
  timbre = 1,
  morph = 0.5,
  freq = 9000,
  volume = 1,
  pin = 9000,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 120 },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FILTERED_NOISE,
  harmonics = 0.8,
  timbre = 1,
  morph = 0.2,
  freq = 261.63,
  volume = 0.21,
  pin = 5000,
  amp = 2.16,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 40, hold = 20, decay = 160 },
  },
}

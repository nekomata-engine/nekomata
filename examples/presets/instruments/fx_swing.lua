-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FILTERED_NOISE,
  harmonics = 0.5,
  timbre = 1,
  morph = 0.5,
  freq = 440,
  volume = 1,
  pin = 700,
  amp = 1.39,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 60, hold = 10, decay = 110 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 22, attack = 75, hold = 0, decay = 110 },
  },
}

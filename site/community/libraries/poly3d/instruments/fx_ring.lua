-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.648,
  timbre = 0.25,
  morph = 0.5,
  freq = 2093,
  volume = 0.378,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 90, decay = 110 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -4, attack = 0, hold = 28, decay = 0 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -3, attack = 0, hold = 56, decay = 0 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -5, attack = 0, hold = 84, decay = 0 },
  },
}

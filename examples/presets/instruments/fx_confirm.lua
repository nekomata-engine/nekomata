-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.477,
  timbre = 0.3,
  morph = 0.5,
  freq = 1046.5,
  volume = 0.36,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 110, decay = 220 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -7, attack = 0, hold = 70, decay = 0 },
  },
}

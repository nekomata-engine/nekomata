-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.35,
  morph = 1,
  freq = 262,
  volume = 0.8,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 60, decay = 120 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 180, hold = synth.FOREVER, decay = 0 },
  },
}

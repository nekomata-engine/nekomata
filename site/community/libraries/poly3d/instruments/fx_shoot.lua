-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.477,
  timbre = 0.5,
  morph = 0.7,
  freq = 1760,
  volume = 0.315,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 200 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -30, attack = 160, hold = synth.FOREVER, decay = 0 },
  },
}

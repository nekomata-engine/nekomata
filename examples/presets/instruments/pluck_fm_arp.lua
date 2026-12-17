-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.477,
  timbre = 0.4,
  morph = 0.5,
  freq = 440,
  volume = 0.5,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 160 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.35, attack = 0, hold = 0, decay = 90 },
  },
}

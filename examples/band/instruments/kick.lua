-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.5,
  timbre = 0,
  morph = 0.5,
  freq = 110,
  volume = 1,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 140 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -24, attack = 60, hold = 60000, decay = 0 },
  },
  slide_ms = 60,
}

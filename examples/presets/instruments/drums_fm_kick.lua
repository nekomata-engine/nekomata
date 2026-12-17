-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.235,
  timbre = 0,
  morph = 0.5,
  freq = 52,
  volume = 0.62,
  pin = 52,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 320 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 40, attack = 0, hold = 0, decay = 45 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = 1, attack = 0, hold = 4, decay = 10 },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.235,
  timbre = 0.6,
  morph = 0.5,
  freq = 50,
  volume = 0.66,
  pin = 50,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 220 },
    { shape = synth.DRUM, dest = synth.TIMBRE, amount = -0.6, attack = 0, hold = 0, decay = 40 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 24, attack = 0, hold = 0, decay = 50 },
  },
}

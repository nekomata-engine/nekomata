-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FILTERED_NOISE,
  harmonics = 0.9,
  timbre = 1,
  morph = 0.3,
  freq = 8000,
  volume = 1,
  pin = 8000,
  amp = 4,
  aux = 0,
  mods = {
    { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 40 },
  },
}

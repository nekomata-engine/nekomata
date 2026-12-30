-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.WAVETABLE,
  harmonics = 0.1,
  timbre = 0.3,
  morph = 0.3,
  freq = 660,
  volume = 0.6,
  amp = 1.14,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 20, decay = 50 },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FILTERED_NOISE,
  harmonics = 0.5,
  timbre = 1,
  morph = 0.35,
  freq = 440,
  volume = 0.792,
  pin = 800,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 20, hold = 50, decay = 150 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 20, attack = 170, hold = synth.FOREVER, decay = 0 },
  },
}

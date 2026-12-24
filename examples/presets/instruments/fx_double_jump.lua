-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.35,
  morph = 1,
  freq = 392,
  volume = 1,
  filter = synth.HIGHPASS,
  cutoff = 0.3,
  resonance = 0,
  amp = 1.05,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 60, decay = 110 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 170, hold = synth.FOREVER, decay = 0 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -7, attack = 0, hold = 60, decay = 0 },
  },
}

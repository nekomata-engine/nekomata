-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.3,
  morph = 1,
  freq = 880,
  volume = 1,
  filter = synth.HIGHPASS,
  cutoff = 0.3,
  resonance = 0,
  amp = 1.44,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 15, decay = 90 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -24, attack = 100, hold = synth.FOREVER, decay = 0 },
  },
}

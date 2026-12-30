-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.4,
  morph = 1,
  freq = 330,
  volume = 0.6,
  filter = synth.HIGHPASS,
  cutoff = 0.3,
  resonance = 0,
  amp = 1.04,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 90, decay = 110 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -16, attack = 200, hold = synth.FOREVER, decay = 0 },
    { lfo = synth.LFO_SQUARE, rate = 28, dest = synth.PITCH, amount = 4 },
  },
}

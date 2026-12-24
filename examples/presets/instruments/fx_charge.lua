-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.3,
  morph = 0,
  freq = 220,
  volume = 0.64,
  filter = synth.HIGHPASS,
  cutoff = 0.3,
  resonance = 0,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 60, decay = 0, sustain = 1, release = 120 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 24, attack = 1200, hold = synth.FOREVER, decay = 0 },
    { lfo = synth.LFO_SINE, rate = 18, dest = synth.PITCH, amount = 0.6 },
    { shape = synth.AHD, dest = synth.MORPH, amount = 0.4, attack = 1200, hold = synth.FOREVER, decay = 0 },
  },
}

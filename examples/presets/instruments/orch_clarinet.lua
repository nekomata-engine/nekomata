-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 1,
  freq = 294,
  volume = 0.87,
  reverb = 0.3,
  filter = synth.LOWPASS,
  cutoff = 0.72,
  resonance = 0,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 30, decay = 80, sustain = 0.9, release = 90 },
  },
}

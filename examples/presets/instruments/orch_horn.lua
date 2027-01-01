-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SIX_OP,
  harmonics = 0.6,
  timbre = 0.45,
  morph = 0.45,
  dx7 = "brass",
  freq = 220,
  volume = 0.66,
  reverb = 0.35,
  filter = synth.LOWPASS,
  cutoff = 0.72,
  resonance = 0,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

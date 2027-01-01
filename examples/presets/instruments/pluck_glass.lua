-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PHASE_DISTORTION,
  harmonics = 0.65,
  timbre = 0.6,
  morph = 0.3,
  freq = 440,
  volume = 1,
  amp = 1.2,
  aux = 0,
  low_pass_gate = true,
  gate_decay = 0.45,
  gate_color = 0.8,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

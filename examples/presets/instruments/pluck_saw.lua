-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.52,
  timbre = 0.7,
  morph = 0,
  freq = 440,
  volume = 1,
  amp = 1.25,
  aux = 0,
  low_pass_gate = true,
  gate_decay = 0.5,
  gate_color = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

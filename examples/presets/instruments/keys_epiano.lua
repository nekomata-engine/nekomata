-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SIX_OP,
  harmonics = 0.75,
  timbre = 0.5,
  morph = 0.5,
  dx7 = "e_piano",
  freq = 261.63,
  volume = 0.42,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.RIDE,
  harmonics = 0.42,
  timbre = 0.6,
  morph = 0.85,
  freq = 262,
  volume = 1,
  pin = 262,
  amp = 1.4,
  aux = 0.3,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

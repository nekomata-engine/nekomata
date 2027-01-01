-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SNARE,
  harmonics = 0.7,
  timbre = 0.6,
  morph = 0.42,
  freq = 200,
  volume = 1,
  pin = 200,
  amp = 1,
  aux = 1,
  degrade = 0.4,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

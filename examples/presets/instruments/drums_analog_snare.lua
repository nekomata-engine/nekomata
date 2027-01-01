-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SNARE,
  harmonics = 0.8,
  timbre = 0.5,
  morph = 0.4,
  freq = 180,
  volume = 1,
  pin = 180,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

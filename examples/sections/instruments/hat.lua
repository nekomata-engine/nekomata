-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.HI_HAT,
  harmonics = 0.75,
  timbre = 0.85,
  morph = 0.2,
  freq = 1600,
  volume = 1,
  pin = 1600,
  amp = 1.5,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

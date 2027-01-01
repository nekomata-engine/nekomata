-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.HI_HAT,
  harmonics = 0.3,
  timbre = 0.9,
  morph = 0.2,
  freq = 270,
  volume = 0.22,
  pin = 270,
  amp = 2,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

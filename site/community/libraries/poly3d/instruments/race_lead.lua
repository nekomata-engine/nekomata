-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.MODAL,
  harmonics = 0.35,
  timbre = 0,
  morph = 0.7,
  freq = 523.25,
  volume = 0.32,
  reverb = 0.12,
  delay_send = 0.1,
  amp = 1.19,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

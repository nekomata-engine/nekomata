-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.STRING,
  harmonics = 0.2,
  timbre = 0.95,
  morph = 0.65,
  freq = 73,
  volume = 1,
  detune = -5,
  amp = 1.5,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

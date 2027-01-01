-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.BASS_DRUM,
  harmonics = 0.4,
  timbre = 0.7,
  morph = 0.35,
  freq = 68,
  volume = 0.8,
  pin = 68,
  amp = 1,
  aux = 1,
  degrade = 0.1667,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

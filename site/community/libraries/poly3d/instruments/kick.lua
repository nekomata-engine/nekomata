-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.BASS_DRUM,
  harmonics = 0.1,
  timbre = 0.3,
  morph = 0.75,
  freq = 50,
  volume = 0.3,
  pin = 50,
  amp = 1.55,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

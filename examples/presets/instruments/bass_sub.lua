-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.235,
  timbre = 0,
  morph = 0.5,
  freq = 55,
  volume = 0.45,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 5, decay = 0, sustain = 1, release = 60 },
  },
}

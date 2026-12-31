-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.CHIPTUNE,
  harmonics = 0,
  timbre = 0.45,
  morph = 0.5,
  freq = 523.25,
  volume = 0.7,
  amp = 1.1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 60 },
  },
}

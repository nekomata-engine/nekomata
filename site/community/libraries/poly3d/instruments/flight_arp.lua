-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.CHIPTUNE,
  harmonics = 0,
  timbre = 0.3,
  morph = 0.4,
  freq = 440,
  volume = 0.19,
  delay_send = 0.3,
  pan = 0.25,
  amp = 3,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 100, decay = 200 },
  },
}

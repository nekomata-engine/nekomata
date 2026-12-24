-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  sample = "crash",
  freq = 261.63,
  volume = 1,
  amp = 0.85,
  degrade = 0.1,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 0, decay = 4000 },
  },
}

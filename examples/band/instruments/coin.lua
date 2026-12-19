-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 1,
  freq = 988,
  volume = 1,
  reverb = 0.3,
  delay_send = 0.4,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 1, hold = 40, decay = 120 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 40, hold = 60000, decay = 0 },
  },
  slide_ms = 40,
}

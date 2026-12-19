-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PARTICLE,
  harmonics = 0,
  timbre = 1,
  morph = 0.5,
  freq = 4000,
  volume = 0.29,
  delay_send = 0.25,
  pin = 14340,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 1, hold = 0, decay = 35 },
  },
  slide_ms = 35,
}

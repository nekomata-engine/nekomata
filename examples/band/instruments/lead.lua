-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0,
  morph = 0,
  freq = 440,
  volume = 1,
  reverb = 0.3,
  delay_send = 0.35,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 6, decay = 120, sustain = 0.6, release = 80 },
  },
}

-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.BASS_DRUM,
  harmonics = 0.85,
  timbre = 0.75,
  morph = 0.52,
  freq = 52,
  volume = 0.6,
  pin = 52,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 12, attack = 0, hold = 0, decay = 30 },
  },
}

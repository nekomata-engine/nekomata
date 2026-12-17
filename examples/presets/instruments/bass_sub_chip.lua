-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.CHIPTUNE,
  harmonics = 0,
  timbre = 0.5,
  morph = 0.3,
  freq = 55,
  volume = 0.6,
  transpose = 12,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 5, decay = 0, sustain = 1, release = 60 },
  },
}

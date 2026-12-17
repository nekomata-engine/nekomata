-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SPEECH,
  harmonics = 0.1,
  timbre = 0.4,
  morph = 0.3,
  freq = 220,
  volume = 1,
  amp = 1.15,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 10, decay = 200, sustain = 0.9, release = 150 },
    { lfo = synth.LFO_SQUARE, sync = synth.SYNC_1_8, dest = synth.MORPH, amount = 0.4 },
  },
}

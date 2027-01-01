-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SIX_OP,
  harmonics = 0.6,
  timbre = 0.5,
  morph = 0.5,
  dx7 = "635532466300000027000000000200025000070007635032466300000027000000000200024800031107632b192b6300000027000000000200014a00021607632519256300000027000000000200015400016207632119216300000027000000000200015400013207631d191d630000002700000000020001630001000763636363323232321e070123000000010003184e4b2054494d50414e49",
  freq = 98,
  volume = 1,
  reverb = 0.3,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

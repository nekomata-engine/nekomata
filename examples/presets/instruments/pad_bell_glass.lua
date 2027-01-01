-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SIX_OP,
  harmonics = 0.3,
  timbre = 0.5,
  morph = 0.5,
  dx7 = "632d142d6300000027000000000200003c000129076320142363000000270000000002000052000200096323142863000000270000000002000032000100076312141963000000270000000002000050000000076328142863000000270000000002000048000311076319141e6300000027000000000200005f00010007636363633232323204010123000000010003184e4b20474c415353424c",
  freq = 523.25,
  volume = 1,
  reverb = 0.5,
  delay_send = 0.3,
  transpose = 12,
  amp = 1.55,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

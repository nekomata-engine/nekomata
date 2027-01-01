-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 1,
  reverb = 0.5,
  parts = {
    {
      model = synth.WAVETABLE,
      harmonics = 0.35,
      timbre = 0.4,
      morph = 0.6,
      amp = 1.48,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 700, decay = 600, sustain = 0.8, release = 1800 },
        { lfo = synth.LFO_SINE, rate = 0.1, dest = synth.MORPH, amount = 0.2 },
      },
    },
    {
      model = synth.SIX_OP,
      harmonics = 0.3,
      timbre = 0.5,
      morph = 0.5,
      dx7 = "1619141e504b460027000000000200002a00000007221e141e635f5a00270000000002000058000100041819141e504b460027000000000200002d00020007211e141e635f5a002700000000020000580001000a1919141e504b460027000000000200003200010007231e141e635f5a0027000000000200005c00010007636363633232323204020123000000010003184e4b20534f4654504144",
      amp = 0.74,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

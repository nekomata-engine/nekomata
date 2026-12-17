-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 0.93,
  parts = {
    {
      model = synth.SIX_OP,
      harmonics = 0.45,
      timbre = 0.4,
      morph = 0.5,
      dx7 = "e_piano",
      amp = 1,
      aux = 0,
    },
    {
      model = synth.VA,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 1,
      amp = 0.3,
      aux = 0,
      low_pass_gate = true,
      gate_decay = 0.75,
      gate_color = 0.2,
    },
  },
}

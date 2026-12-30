-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 392,
  volume = 0.26,
  reverb = 0.4,
  parts = {
    {
      model = synth.STRING,
      harmonics = 0.25,
      timbre = 0.45,
      morph = 0.7,
      detune = -6,
      amp = 2.6,
      aux = 0,
    },
    {
      model = synth.MODAL,
      harmonics = 0.27,
      timbre = 0.1,
      morph = 0.45,
      transpose = 12,
      detune = -6,
      amp = 0.7,
      aux = 0,
    },
  },
}

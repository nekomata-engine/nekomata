-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 72,
  volume = 0.3,
  parts = {
    {
      model = synth.BASS_DRUM,
      harmonics = 0.25,
      timbre = 0.5,
      morph = 0.8,
      pin = 72,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
    {
      model = synth.MODAL,
      harmonics = 0.18,
      timbre = 0.1,
      morph = 0.6,
      pin = 115,
      delay = 4,
      amp = 0.62,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}

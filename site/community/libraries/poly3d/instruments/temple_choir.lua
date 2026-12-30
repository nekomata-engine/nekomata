-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.19,
  reverb = 0.45,
  parts = {
    {
      model = synth.SPEECH,
      harmonics = 0.5,
      timbre = 0.45,
      morph = 0.3,
      amp = 1.55,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 300, decay = 200, sustain = 0.9, release = 700 },
        { lfo = synth.LFO_SINE, rate = 0.15, dest = synth.MORPH, amount = 0.06 },
      },
    },
    {
      model = synth.SPEECH,
      harmonics = 0.25,
      timbre = 0.5,
      morph = 0.3,
      detune = 10,
      amp = 1.1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 300, decay = 200, sustain = 0.9, release = 700 },
        { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.08 },
      },
    },
  },
}

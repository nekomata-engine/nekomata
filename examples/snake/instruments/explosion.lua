-- Instrument file written by nekomata migrate from sfx/explosion.wav: the
-- sample played once, at the speed it was recorded (C4).
return {
  sample = "explosion",
  freq = 261.63,
  volume = 1,
  amp = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
  },
}

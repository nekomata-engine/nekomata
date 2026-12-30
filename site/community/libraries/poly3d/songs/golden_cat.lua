-- The golden cat is found: the temple's music ends on D major.
return {
  bpm = 100,
  instruments = {
    harp = require("instruments.temple_harp"),
    choir = require("instruments.temple_choir"),
    drum = require("instruments.temple_drum"),
  },
  phrases = {
    harp = { instrument = "harp", steps = "D3, A3, D4, F#4, A4, D5, F#5, A5, D6, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -" },
    low = { instrument = "choir", steps_per_beat = 1, steps = "-, D3, &, &, &, &, &, -" },
    middle = { instrument = "choir", steps_per_beat = 1, steps = "-, A3, &, &, &, &, &, -" },
    high = { instrument = "choir", steps_per_beat = 1, steps = "-, F#4, &, &, &, &, &, -" },
    drum = { instrument = "drum", steps_per_beat = 1, steps = "-, -, C2, -, -, -, -, -" },
  },
  chains = { harp = { "harp" }, low = { "low" }, middle = { "middle" }, high = { "high" }, drum = { "drum" } },
  rows = { { "harp", "low", "middle", "high", "drum", stop = true } },
}

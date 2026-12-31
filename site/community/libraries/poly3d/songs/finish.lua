-- After the race: row 0 is for the winner, and row 1 for everyone else.
return {
  bpm = 152,
  instruments = {
    snare = require("instruments.snare"),
    crash = require("instruments.crash"),
    bass = require("instruments.race_bass"),
    brass = require("instruments.race_brass"),
    lead = require("instruments.race_lead"),
  },
  phrases = {
    -- F, G, and a long C
    win_lo = { instrument = "brass", steps_per_beat = 4, steps = "A4, -, A4, A4, A4, -, A4, -, B4, -, B4, B4, B4, -, B4, -, G4, &, &, &, &, &, &, &, &, &, &, &, -, -, -, -" },
    win_hi = { instrument = "brass", steps_per_beat = 4, steps = "C5, -, C5, C5, C5, -, C5, -, D5, -, D5, D5, D5, -, D5, -, E5, &, &, &, &, &, &, &, &, &, &, &, -, -, -, -" },
    win_bs = { instrument = "bass", steps_per_beat = 2, steps = "F2, -, F2, -, G2, -, G2, -, C2, &, &, &, &, &, -, -" },
    win_run = { instrument = "lead", steps_per_beat = 4, steps = "-, -, -, -, -, -, -, -, -, -, -, -, -, -, -, -, C5, E5, G5, C6, E5, G5, C6, E6, G6, -, -, -, -, -, -, -" },
    win_roll = { instrument = "snare", steps = {
      "C2", "-", "C2", "C2", "C2", "-", "C2", "-", "C2", "-", "C2", "C2", "C2", "C2", "C2", "C2",
      { note = "C2", instrument = "crash" }, "&", "&", "&", "&", "&", "&", "&", "&", "&", "&", "&", "&", "&", "&", "&",
    } },
    -- A minor, F, and a short C
    lose_ld = { instrument = "lead", steps_per_beat = 2, steps = "E5, -, C5, -, A4, -, C5, -, A4, -, F4, -, G4, -, C5, -" },
    lose_bs = { instrument = "bass", steps_per_beat = 2, steps = "A2, &, &, -, A2, -, -, -, F2, &, &, -, G2, -, C2, -" },
  },
  chains = {
    win_lo = { "win_lo" },
    win_hi = { "win_hi" },
    win_bs = { "win_bs" },
    win_run = { "win_run" },
    win_roll = { "win_roll" },
    lose_ld = { "lose_ld" },
    lose_bs = { "lose_bs" },
  },
  rows = {
    { "win_lo", "win_hi", "win_bs", "win_run", "win_roll", stop = true },
    { "lose_ld", "lose_bs", stop = true },
  },
}

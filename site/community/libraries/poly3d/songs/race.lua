-- The kart race's music, in C major. Rows 0 and 1 go around until the last lap,
-- which plays from row 2: a bar of drums that sets a faster tempo, and then the
-- same two parts.
return {
  bpm = 152,
  instruments = {
    kick = require("instruments.kick"),
    snare = require("instruments.snare"),
    shaker = require("instruments.race_shaker"),
    bass = require("instruments.race_bass"),
    organ = require("instruments.race_organ"),
    lead = require("instruments.race_lead"),
    brass = require("instruments.race_brass"),
  },
  phrases = {
    kick = { instrument = "kick", steps_per_beat = 2, steps = "C2, -, -, C2, C2, -, -, -" },
    snare = { instrument = "snare", steps = "-, -, -, -, C2, -, -, -, -, -, C2, -, C2, -, -, -" },
    fill = { instrument = "snare", steps = "-, -, -, -, C2, -, -, C2, C2, -, C2, -, C2, C2, C2, C2" },
    shaker = { instrument = "shaker", steps = { { note = "C4", volume = 0.5 }, { note = "C4", volume = 0.3 }, "C4", { note = "C4", volume = 0.3 } } },
    faster = {
      instrument = "snare",
      steps = { { note = "C2", cmd = "TPOB0" }, "-", "C2", "-", "C2", "-", "C2", "-", "C2", "C2", "C2", "C2", "C2", "C2", "C2", "C2" },
    },
    fast_br = { instrument = "brass", steps_per_beat = 2, steps = "G4, -, G4, -, G4, A4, B4, -" },
    -- One bar on C, on the first beat and between the others, and half a bar.
    bass = { instrument = "bass", steps_per_beat = 2, steps = "C2, -, -, C2, G2, -, C3, -" },
    bass_hf = { instrument = "bass", steps_per_beat = 2, steps = "C2, -, -, C2" },
    -- The organ plays two notes of each chord, between the beats.
    organ = { instrument = "organ", steps_per_beat = 4, steps = "-, -, C4, -, -, -, C4, -, -, -, C4, -, -, -, C4, C4" },
    organ_hf = { instrument = "organ", steps_per_beat = 4, steps = "-, -, C4, -, -, -, C4, -" },
    lead_a = {
      instrument = "lead",
      steps_per_beat = 2,
      steps = {
        "G4", "-", "C5", "E5", "-", "G5", "-", "E5",
        "-", "C5", "-", "A4", "C5", "-", "E5", "-",
        "F5", "-", "A5", "-", "F5", "C5", "-", "F5",
        "-", "D5", "-", "B4", "D5", "-", "G5", "-",
        "E5", "-", "C5", "E5", "-", "G5", "-", "C6",
        "-", "A5", "-", "E5", "A5", "-", "G5", "E5",
        "F5", "-", "D5", "F5", "G5", "-", "F5", "D5",
        "C5", "-", "G4", "-", "C5", "-", "-", "-",
      },
    },
    lead_b = {
      instrument = "lead",
      steps_per_beat = 2,
      steps = {
        "A5", "-", "F5", "-", "A5", "-", "C6", "-",
        "B5", "-", "G5", "-", "D5", "-", "G5", "-",
        "G5", "-", "E5", "G5", "-", "B5", "-", "G5",
        "A5", "-", "E5", "-", "C5", "-", "E5", "-",
        "F5", "-", "A5", "-", "C6", "-", "A5", "-",
        "D6", "-", "B5", "-", "G5", "-", "A5", "B5",
        "C6", "-", "G5", "-", "E5", "-", "G5", "-",
        "G5", "-", "-", "D5", "G4", "-", "B4", "D5",
      },
    },
    brass_b = {
      instrument = "brass",
      steps_per_beat = 2,
      steps = {
        "A4", "&", "&", "&", "&", "&", "-", "-",
        "B4", "&", "&", "&", "&", "&", "-", "-",
        "B4", "&", "&", "&", "&", "&", "-", "-",
        "C5", "&", "&", "&", "&", "&", "-", "-",
        "A4", "&", "&", "&", "&", "&", "-", "-",
        "B4", "&", "&", "&", "&", "&", "-", "-",
        "G4", "&", "&", "&", "&", "&", "-", "-",
        "G4", "-", "G4", "G4", "-", "G4", "B4", "-",
      },
    },
  },
  chains = {
    kick = { "kick" },
    snare = { "snare", "snare", "snare", "snare", "snare", "snare", "snare", "fill" },
    shaker = { "shaker" },
    faster = { "faster" },
    fast_br = { "fast_br" },
    -- C, A minor, F, G, C, A minor, D minor and G, C
    bass_a = {
      "bass", { phrase = "bass", transpose = -3 }, { phrase = "bass", transpose = 5 }, { phrase = "bass", transpose = -5 },
      "bass", { phrase = "bass", transpose = -3 }, { phrase = "bass_hf", transpose = 2 }, { phrase = "bass_hf", transpose = -5 }, "bass",
    },
    low_a = {
      { phrase = "organ", transpose = 4 }, "organ", { phrase = "organ", transpose = -3 }, { phrase = "organ", transpose = -1 },
      { phrase = "organ", transpose = 4 }, "organ", { phrase = "organ_hf", transpose = 2 }, { phrase = "organ_hf", transpose = -1 }, { phrase = "organ", transpose = 4 },
    },
    high_a = {
      { phrase = "organ", transpose = 7 }, { phrase = "organ", transpose = 4 }, "organ", { phrase = "organ", transpose = 2 },
      { phrase = "organ", transpose = 7 }, { phrase = "organ", transpose = 4 }, { phrase = "organ_hf", transpose = 5 }, { phrase = "organ_hf", transpose = 2 }, { phrase = "organ", transpose = 7 },
    },
    -- F, G, E minor, A minor, F, G, C, G
    bass_b = {
      { phrase = "bass", transpose = 5 }, { phrase = "bass", transpose = -5 }, { phrase = "bass", transpose = 4 }, { phrase = "bass", transpose = -3 },
      { phrase = "bass", transpose = 5 }, { phrase = "bass", transpose = -5 }, "bass", { phrase = "bass", transpose = -5 },
    },
    low_b = {
      { phrase = "organ", transpose = -3 }, { phrase = "organ", transpose = -1 }, { phrase = "organ", transpose = -1 }, "organ",
      { phrase = "organ", transpose = -3 }, { phrase = "organ", transpose = -1 }, { phrase = "organ", transpose = 4 }, { phrase = "organ", transpose = -1 },
    },
    high_b = {
      "organ", { phrase = "organ", transpose = 2 }, { phrase = "organ", transpose = 7 }, { phrase = "organ", transpose = 4 },
      "organ", { phrase = "organ", transpose = 2 }, { phrase = "organ", transpose = 7 }, { phrase = "organ", transpose = 2 },
    },
    lead_a = { "lead_a" },
    lead_b = { "lead_b" },
    brass_b = { "brass_b" },
  },
  rows = {
    { "kick", "snare", "shaker", "bass_a", "low_a", "high_a", "lead_a", loop_start = true },
    { "kick", "snare", "shaker", "bass_b", "low_b", "high_b", "lead_b", "brass_b", loop_back = true },
    { false, "faster", false, false, false, false, false, "fast_br" },
    { "kick", "snare", "shaker", "bass_a", "low_a", "high_a", "lead_a", loop_start = true },
    { "kick", "snare", "shaker", "bass_b", "low_b", "high_b", "lead_b", "brass_b", loop_back = true },
  },
}

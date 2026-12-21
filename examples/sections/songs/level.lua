-- The level's song, in sections. Tracks, left to right: bass, melody, pad,
-- kick, snare, hat. Every phrase is one bar of 16 steps.
--
--   row 0  intro   plays once, then play goes on to row 1
--   row 1  calm    loop_start + loop_back: loops on itself (two bars)
--   row 2  combat  loop_start
--   row 3  combat  loop_back: back to row 2
--   row 4  outro   stop: the song ends
--
-- Open it with `nekomata tools examples/sections`; the song editor keeps
-- the data but drops these comments when it saves.
return {
  bpm = 120,
  instruments = {
    bass = require("instruments.bass"),
    acid = require("instruments.acid"),
    pad = require("instruments.pad"),
    bell = require("instruments.bell"),
    lead = require("instruments.lead"),
    kick = require("instruments.kick"),
    snare = require("instruments.snare"),
    hat = require("instruments.hat"),
  },
  phrases = {
    -- Intro: a rising bell arpeggio over the pad.
    intro = {
      instrument = "bell",
      steps = {
        "A4", "-", "C5", "-",
        "E5", "-", "A5", "&",
        "&", "&", "G5", "-",
        "E5", "&", "&", "-",
      },
    },
    pad_a = {
      instrument = "pad",
      steps = {
        "A3", "&", "&", "&",
        "&", "&", "&", "&",
        "&", "&", "&", "&",
        "&", "&", "&", "&",
      },
    },

    -- Calm: slow bass, pad and a sparse bell, no drums.
    soft = {
      instrument = "bass",
      steps = {
        "A2", "&", "&", "&",
        "-", "-", "-", "-",
        "E2", "&", "&", "&",
        "-", "-", "-", "-",
      },
    },
    motif1 = {
      instrument = "bell",
      steps = {
        "E5", "&", "&", "&",
        "-", "-", "C5", "&",
        "&", "&", "-", "-",
        "B4", "&", "-", "-",
      },
    },
    motif2 = {
      instrument = "bell",
      steps = {
        "C5", "&", "&", "&",
        "-", "-", "A4", "&",
        "&", "&", "-", "-",
        "F4", "&", "-", "-",
      },
    },

    -- Combat: driving acid bass, a lead and a full beat.
    acid_a = {
      instrument = "acid",
      steps = {
        "A2", "A2", "A3", "A2",
        "-", "A2", "G2", "A2",
        "A2", "-", "A3", "A2",
        "C3", "A2", "G2", "E2",
      },
    },
    acid_fg = {
      instrument = "acid",
      steps = {
        "F2", "F2", "F3", "F2",
        "-", "F2", "E2", "F2",
        "G2", "G2", "G3", "G2",
        "-", "G2", "B2", "D3",
      },
    },
    lead_a = {
      instrument = "lead",
      steps = {
        "A4", "&", "C5", "&",
        "E5", "&", "D5", "C5",
        "D5", "&", "&", "-",
        "E5", "-", "C5", "-",
      },
    },
    lead_fg = {
      instrument = "lead",
      steps = {
        "F5", "&", "E5", "&",
        "C5", "&", "A4", "&",
        "B4", "&", "D5", "&",
        "G5", "&", "&", "-",
      },
    },
    kick = {
      instrument = "kick",
      steps = {
        "C2", "-", "-", "-",
        "C2", "-", "-", "-",
        "C2", "-", "-", "-",
        "C2", "-", "-", "-",
      },
    },
    snare = {
      instrument = "snare",
      steps = {
        "-", "-", "-", "-",
        "C3", "-", "-", "-",
        "-", "-", "-", "-",
        "C3", "-", "-", "C3",
      },
    },
    hat = {
      instrument = "hat",
      steps = {
        "-", "-", "C6", "-",
        "-", "-", "C6", "-",
        "-", "-", "C6", "-",
        "-", "-", "C6", "C6",
      },
    },

    -- Outro: one kick, a falling bell line, the bass and pad ringing out.
    e_bass = {
      instrument = "bass",
      steps = {
        "A2", "&", "&", "&",
        "&", "&", "&", "&",
        "&", "&", "&", "&",
        "&", "&", "&", "-",
      },
    },
    e_bell = {
      instrument = "bell",
      steps = {
        "E5", "-", "C5", "-",
        "A4", "-", "E4", "-",
        "A4", "&", "&", "&",
        "&", "&", "&", "-",
      },
    },
    e_kick = {
      instrument = "kick",
      steps = {
        "C2", "-", "-", "-",
        "-", "-", "-", "-",
        "-", "-", "-", "-",
        "-", "-", "-", "-",
      },
    },
  },
  chains = {
    intro = { "intro" },
    in_pad = { "pad_a" },
    -- Two bars: A minor, then the same phrase a major third down (F).
    c_bass = { "soft", { phrase = "soft", transpose = -4 } },
    c_bell = { "motif1", "motif2" },
    c_pad = { "pad_a", { phrase = "pad_a", transpose = -4 } },
    acid_a = { "acid_a" },
    acid_fg = { "acid_fg" },
    lead_a = { "lead_a" },
    lead_fg = { "lead_fg" },
    kick = { "kick" },
    snare = { "snare" },
    hat = { "hat" },
    e_bass = { "e_bass" },
    e_bell = { "e_bell" },
    e_pad = { "pad_a" },
    e_kick = { "e_kick" },
  },
  rows = {
    { false, "intro", "in_pad" },
    { "c_bass", "c_bell", "c_pad", loop_start = true, loop_back = true },
    { "acid_a", "lead_a", false, "kick", "snare", "hat", loop_start = true },
    { "acid_fg", "lead_fg", false, "kick", "snare", "hat", loop_back = true },
    { "e_bass", "e_bell", "e_pad", "e_kick", stop = true },
  },
}

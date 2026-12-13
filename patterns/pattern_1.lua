-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    drum_1 = {
      { note = "F3", volume = 1 }, "-", "-", "-",
      { note = "F3", volume = 1 }, "-", "-", "-",
      { note = "F3", volume = 1 }, "-", "-", "-",
      { note = "F3", volume = 1 }, "-", "-", "-",
    },
    hat = {
      "-", "-", { note = "F4", volume = 1 }, "-",
      "-", "-", { note = "F4", volume = 1 }, "-",
      "-", "-", { note = "F4", volume = 1 }, "-",
      "-", "-", { note = "F4", volume = 1 }, "-",
    },
    pad_1 = {
      { note = "C4", volume = 0.5 }, "&", "&", "&",
      "&", "&", "&", "&",
      "&", "&", "&", "&",
      "&", "&", "&", "&",
    },
  },
  opts = {
    bpm = 130,
    steps_per_beat = 4,
    loop = true,
    patches = {
      drum_1 = require("patches.kick"),
      hat = require("patches.hat"),
      pad_1 = require("patches.pad_1"),
    },
  },
}

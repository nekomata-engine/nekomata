-- The cat's animations, as the animation editor writes them: plain data,
-- one entry per animation. Change a duration and save while the game
-- runs to see it take effect at once.
return {
  idle = {
    mode = "loop",
    frames = {
      { spr = 1, ms = 1200 },
      { spr = 2, ms = 150 },
    },
  },
  walk = {
    mode = "loop",
    frames = {
      { spr = 1, ms = 150, event = "step" },
      { spr = 2, ms = 150 },
    },
  },
  bonk = {
    mode = "once",
    frames = {
      { spr = 2, ms = 80, event = "bonk" },
      { spr = 1, ms = 80 },
      { spr = 2, ms = 400 },
    },
  },
}

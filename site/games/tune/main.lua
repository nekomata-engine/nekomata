-- Plays a community tune on the site: its own files, plus this.

TuneStale = true

function _config()
  return { name = "Tune" }
end

function _init()
  TuneStale = true
end

function _update(_dt)
  if TuneStale then
    song.stop_all()
    Tune = song.compile(require("songs.tune"))
    song.play(Tune)
    TuneStale = false
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.circ_fill(160, 90, 46 + math.sin(neko.elapsed * 2) * 2, gfx.COLOR_PEACH)
  if not Tune then return end -- the first draw can come before an update
  for track = 0, 7 do
    local _, _, step = song.position(Tune, track)
    if step then
      local y = 24 + track * 18
      for i = 0, 15 do
        local on = i == step % 16
        gfx.rect_fill(40 + i * 15, y, 11, 11, on and gfx.COLOR_YELLOW or gfx.COLOR_INDIGO, on and 1 or 0.6)
      end
    end
  end
end

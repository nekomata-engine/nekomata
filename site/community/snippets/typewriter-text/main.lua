-- Dialog that types itself out. J finishes the line, then shows the next.

local LINES = {
  "A cat that lives long enough\ngrows a second tail.",
  "Then it learns to talk.",
  "Mostly about dinner.",
}
local LETTERS_PER_SECOND = 28
local BLIP = { model = synth.VA, morph = 1, freq = 520, volume = 0.25, decay = 25 }

function _init()
  State = { line = 1, shown = 0 }
end

function _update(dt)
  local text = LINES[State.line]
  if input.pressed(input.BTN1) then
    if State.shown < #text then
      State.shown = #text
    else
      State.line = State.line % #LINES + 1
      State.shown = 0
    end
    return
  end

  local before = math.floor(State.shown)
  State.shown = math.min(State.shown + LETTERS_PER_SECOND * dt, #text)
  local now = math.floor(State.shown)
  if now > before and text:sub(now, now):match("%w") then synth.sfx(BLIP) end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_PURPLE)
  gfx.rect_fill(20, 110, 280, 56, gfx.COLOR_BLACK)
  gfx.rect(20, 110, 280, 56, gfx.COLOR_PINK)

  local text = LINES[State.line]
  gfx.text(text:sub(1, math.floor(State.shown)), 32, 120, gfx.COLOR_WHITE)
  if State.shown >= #text and util.flash(neko.elapsed, 2) then
    gfx.text("J", 284, 150, gfx.COLOR_YELLOW)
  end
end

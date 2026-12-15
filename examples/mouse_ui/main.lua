-- Bare-bones mouse UI: two buttons, a palette of colour swatches, a
-- difficulty menu, and a draggable box. Shows the click-vs-drag pattern
-- (mouse_pressed for one-shot button clicks, mouse_held + offset
-- tracking for dragging), and lays the widgets out with util.vstack,
-- util.hstack and util.grid instead of hand-placed coordinates.

function _config()
  return { name = "Mouse UI" }
end

local MESSAGE = "Hello, mouse!"
local BOX_START = { x = 56, y = 124, w = 60, h = 30 }

-- The panel down the left: a row of buttons, the swatches, then a line
-- for the message. A bare number is a height that fills the panel width.
local PANEL = { x = 12, y = 20, w = 150, h = 150 }
local ROWS = util.vstack(PANEL, { 18, 40, 12 }, { gap = 8 })
-- Two equal buttons side by side; a bare number is a width that fills
-- the row's height.
local BUTTONS = util.hstack(ROWS[1], { 72, 72 }, { gap = 6 })
local TOGGLE, RESET = BUTTONS[1], BUTTONS[2]
-- One swatch per palette colour after true white (slots 1-16), in
-- row-major order, so swatch i is palette slot i.
local SWATCHES = util.grid(ROWS[2], 8, 2, { gap = 2 })
local MESSAGE_LINE = ROWS[3]

-- The difficulty menu: a title and buttons sized to their labels,
-- centred in the free space on the right. `align = "center"` centres
-- each item across the stack, so the uneven widths line up on a middle
-- axis; `justify = "center"` centres the whole stack down the area.
local MENU_AREA = { x = 172, y = 20, w = 136, h = 150 }
local MENU_TITLE = "Difficulty"
local DIFFICULTIES = { "Easy", "Normal", "Nightmare" }

-- Returns the title's rect, then one rect per difficulty button. Laid
-- out each frame: it's cheap, and an edit shows on live reload.
local function menu_layout()
  local title_w, title_h = neko.measure_text(MENU_TITLE)
  local sizes = { { w = title_w, h = title_h } }
  for i, name in ipairs(DIFFICULTIES) do
    local w = neko.measure_text(name)
    sizes[i + 1] = { w = w + 12, h = 18 } -- 6 px of padding each side
  end
  local rects = util.vstack(MENU_AREA, sizes, { gap = 4, align = "center", justify = "center" })
  return table.remove(rects, 1), rects
end

local function copy_rect(r)
  return { x = r.x, y = r.y, w = r.w, h = r.h }
end

function _init()
  State = {
    message_visible = false,
    box = copy_rect(BOX_START),
    box_color = gfx.COLOR_LIGHT_GRAY,
    difficulty = 2, -- index into DIFFICULTIES
    -- When non-nil, holds the offset from the cursor to the box's
    -- top-left at the moment the drag started. Tracking the offset
    -- (instead of snapping the box's center to the cursor) keeps the
    -- box from jumping under the pointer when you grab it from a corner.
    drag_offset = nil,
  }
end

function _update(_dt)
  local mx, my = input.mouse()
  local mouse = { x = mx, y = my }
  local in_bounds = mx >= 0 and mx < neko.GAME_W and my >= 0 and my < neko.GAME_H
  -- Buttons and swatches fire only on the press edge, so holding the
  -- mouse down doesn't repeat the click every frame.
  local clicked = in_bounds and input.mouse_pressed(input.MOUSE_LEFT)

  if clicked and util.point_in_rect(mouse, TOGGLE) then
    State.message_visible = not State.message_visible
  end
  if clicked and util.point_in_rect(mouse, RESET) then
    State.box = copy_rect(BOX_START)
  end
  for i, swatch in ipairs(SWATCHES) do
    if clicked and util.point_in_rect(mouse, swatch) then
      State.box_color = i -- swatch i shows palette slot i
    end
  end
  local _, options = menu_layout()
  for i, option in ipairs(options) do
    if clicked and util.point_in_rect(mouse, option) then
      State.difficulty = i
    end
  end

  -- Drag start: only when the press edge lands inside the box.
  if clicked and util.point_in_rect(mouse, State.box) then
    State.drag_offset = { x = State.box.x - mx, y = State.box.y - my }
  end

  -- While held, follow the cursor with the original grab offset.
  if State.drag_offset and input.mouse_held(input.MOUSE_LEFT) then
    State.box.x = mx + State.drag_offset.x
    State.box.y = my + State.drag_offset.y
  else
    State.drag_offset = nil
  end
end

-- `selected` marks the menu's current pick.
local function draw_button(rect, label, mouse, selected)
  local hovered = util.point_in_rect(mouse, rect)
  local fill
  if hovered and input.mouse_held(input.MOUSE_LEFT) then
    fill = gfx.COLOR_DARK_BLUE
  elseif hovered then
    fill = gfx.COLOR_INDIGO
  elseif selected then
    fill = gfx.COLOR_DARK_GREEN
  else
    fill = gfx.COLOR_DARK_GRAY
  end
  gfx.rect_fill(rect.x, rect.y, rect.w, rect.h, fill)
  gfx.rect(rect.x, rect.y, rect.w, rect.h, gfx.COLOR_WHITE)
  gfx.text(label, rect.x + 6, rect.y + 4, gfx.COLOR_WHITE)
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_PURPLE)

  local mx, my = input.mouse()
  local mouse = { x = mx, y = my }
  draw_button(TOGGLE, "Toggle msg", mouse)
  draw_button(RESET, "Reset box", mouse)

  for i, swatch in ipairs(SWATCHES) do
    gfx.rect_fill(swatch.x, swatch.y, swatch.w, swatch.h, i)
    -- Outline the picked colour, and the one under the mouse.
    if i == State.box_color or util.point_in_rect(mouse, swatch) then
      gfx.rect(swatch.x, swatch.y, swatch.w, swatch.h, gfx.COLOR_WHITE)
    end
  end

  if State.message_visible then
    gfx.text(MESSAGE, MESSAGE_LINE.x, MESSAGE_LINE.y, gfx.COLOR_YELLOW)
  end

  -- The menu area's outline shows the space the stack is centred in.
  gfx.rect(MENU_AREA.x, MENU_AREA.y, MENU_AREA.w, MENU_AREA.h, gfx.COLOR_DARK_GRAY)
  local title, options = menu_layout()
  gfx.text(MENU_TITLE, title.x, title.y, gfx.COLOR_WHITE)
  for i, option in ipairs(options) do
    draw_button(option, DIFFICULTIES[i], mouse, i == State.difficulty)
  end

  -- The box's outline shows hover and drag, so the interaction State
  -- is readable without a tutorial; its fill is the picked swatch.
  local outline
  if State.drag_offset then
    outline = gfx.COLOR_PINK
  elseif util.point_in_rect(mouse, State.box) then
    outline = gfx.COLOR_PEACH
  else
    outline = gfx.COLOR_WHITE
  end
  local box = State.box
  gfx.rect_fill(box.x, box.y, box.w, box.h, State.box_color)
  gfx.rect(box.x, box.y, box.w, box.h, outline)
  -- Palette slots up to dark gray are the dark ones: label them white.
  local label = State.box_color <= gfx.COLOR_DARK_GRAY and gfx.COLOR_WHITE or gfx.COLOR_BLACK
  gfx.text("drag me", box.x + 8, box.y + 10, label)

  gfx.text("Click buttons, colours, a difficulty. Drag the box.", 4, 4, gfx.COLOR_WHITE)
end

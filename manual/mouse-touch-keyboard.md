# Mouse, touch and keyboard

For games that are played with the mouse, with fingers on the screen, or with keys that
aren't [actions](input.md). All positions are in game pixels, the same as for `gfx`,
whatever the size of the window.

```lua
local BUTTON = { x = 120, y = 80, w = 80, h = 20 }

function _init()
  State = { clicks = 0 }
end

function _update()
  local is_over = input.mouse_over(BUTTON.x, BUTTON.y, BUTTON.w, BUTTON.h)
  if is_over and input.mouse_pressed(input.MOUSE_LEFT) then
    State.clicks = State.clicks + 1
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.rect(BUTTON.x, BUTTON.y, BUTTON.w, BUTTON.h, gfx.COLOR_WHITE)
  gfx.text("Clicks: " .. State.clicks, BUTTON.x + 8, BUTTON.y + 6, gfx.COLOR_WHITE)
end
```

## Mouse

- `input.mouse()`: the cursor's position, `x, y`. Over the letterbox bars the values are
  outside `0..neko.GAME_W` and `0..neko.GAME_H`.
- `input.mouse_pressed(button)`: true in the frame `button` goes down. The buttons are
  `input.MOUSE_LEFT`, `input.MOUSE_RIGHT` and `input.MOUSE_MIDDLE`.
- `input.mouse_held(button)`: true while `button` is held.
- `input.mouse_released(button)`: true in the frame `button` goes up.
- `input.mouse_over(x, y, w, h)`: true when the cursor is inside the window and over that
  rectangle. The left and top edges are inside, the right and bottom ones (`x + w`,
  `y + h`) outside. `input.mouse_over(0, 0, neko.GAME_W, neko.GAME_H)` is true when the
  cursor is over the game, not over the letterbox bars.
- `input.mouse_scroll()`: how far the wheel turned this frame. Above 0 is up, below 0 is
  down, and `0` is no scroll. Two fingers on a trackpad work too, and give fractions, so
  compare with `> 0` and `< 0`, not with `== 1`:

  ```lua
  local s = input.mouse_scroll()
  if s > 0 then State.slot = math.max(1, (State.slot or 1) - 1) end
  if s < 0 then State.slot = math.min(8, (State.slot or 1) + 1) end
  ```

- `input.mouse_delta()`: how far the mouse moved this frame. See
  [Steering by mouse movement](#steering-by-mouse-movement).
- `input.set_mouse_visible(visible)`: shows or hides the cursor over the game window.
  Call it in `_init` to hide the cursor before the first frame, for a game that draws
  its own.
- `input.mouse_visible()`: true when the cursor is shown. It follows
  `set_mouse_visible` at once, so this switches it:
  `input.set_mouse_visible(not input.mouse_visible())`.
- `input.set_mouse_grabbed(grabbed)` and `input.mouse_grabbed()`: keep the mouse inside
  the game. See [Holding the mouse](#holding-the-mouse).

[`examples/mouse`](https://github.com/nekomata-engine/nekomata/blob/main/examples/mouse/main.lua)
shows the mouse's functions at work.

## Steering by mouse movement

`input.mouse_delta()` returns `dx, dy`, how far the mouse moved this frame: positive to
the right and down, with fractions, so slow movement on a big window isn't lost. Use it
for a paddle, a dial or a turning view, and `input.mouse()` to point at something.

```lua
function _init()
  State = { paddle_y = 90 }
  input.set_mouse_grabbed(true)
end

function _update()
  local _, dy = input.mouse_delta()
  State.paddle_y = util.clamp(State.paddle_y + dy, 0, neko.GAME_H)
end
```

Hold the mouse for it, as here: `input.mouse()` then stops at the sides of the view, but
`input.mouse_delta()` goes on. A free mouse has a delta too, until it leaves the window.

Like `input.mouse_scroll()`, it's per frame: don't multiply it by `dt`. Movement during
a hitstop isn't kept for later. It returns `0, 0` for what isn't the player's hand moving
the mouse:

- the frame the mouse is taken or let go;
- the pause menu, a script error or another window in front, and the first frame after
  them;
- a finger on the web, the window changing size, and the first move after either;
- always on Android and in `nekomata check`.

## Holding the mouse

`input.set_mouse_grabbed(true)` keeps the mouse inside the game view, and `false` lets it
go. Use it in games that aim with the mouse, where a click outside the window would
switch to another program. `input.mouse_grabbed()` is true while the mouse is held, which
starts on the next frame at the earliest. While it is held:

- the cursor is hidden, whatever `set_mouse_visible` says, so draw your own;
- `input.mouse()` follows the movement and stops at the sides of the view, so it never
  reports the letterbox bars.

The engine lets go in the pause menu, on a script error and while another window is in
front, and takes the mouse again afterwards, where it was. A reset lets go for good.
There is nothing to hold on Android.

**On the web, the browser decides.** It gives the mouse only on a click or a key press,
so a call made in `_init` takes effect at the player's next one. Esc takes the mouse back
and opens the pause menu. Some pages that embed a game don't allow it at all. Show a hint
while the mouse is free:

```lua
if not input.mouse_grabbed() then
  gfx.text("Click to play", 8, 8, gfx.COLOR_WHITE)
end
```

## Touch

For games where players tap or drag things on the screen. The engine follows up to
`input.MAX_TOUCHES` fingers (8), on Android and in browsers. Native desktop reports no
fingers.

```lua
function _init()
  State = { taps = 0 }
end

function _update()
  for i = 1, input.MAX_TOUCHES do
    if input.touch_pressed(i) then State.taps = State.taps + 1 end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Taps: " .. State.taps, 8, 8, gfx.COLOR_WHITE)
  for i = 1, input.MAX_TOUCHES do
    local x, y = input.touch(i)
    if x and y then gfx.circ(x, y, 12, gfx.COLOR_YELLOW) end
  end
end
```

- `input.touch(i)`: the position of finger `i`, `x, y`, or `nil` when there is no such
  finger. In the frame a finger lifts, it still returns where that was. A finger on the
  letterbox bars is outside `0..neko.GAME_W` and `0..neko.GAME_H`, as with the mouse.
- `input.touch_pressed(i)`: true in the frame finger `i` lands.
- `input.touch_held(i)`: true while finger `i` is down.
- `input.touch_released(i)`: true in the frame finger `i` lifts.
- `input.touch_overlay_visible()`: true while the player sees the on-screen buttons. See
  below.

**A finger keeps its number until it lifts**, even when another one lifts first. So you
can store the number when a drag starts, and follow that finger. A new finger takes the
lowest free number, so the fingers on the screen can be 1 and 3: always loop up to
`input.MAX_TOUCHES`, as above. A number outside `1..input.MAX_TOUCHES` reads as no finger.

**The first finger is the mouse too.** On the web and on Android, `input.mouse()` follows
it, and it counts as `input.MOUSE_LEFT`. A game that only needs one finger can use the
mouse functions for both. A game that reads both would count a tap twice.

Fingers are read once per frame, so a tap shorter than a frame is missed.
[`examples/touch`](https://github.com/nekomata-engine/nekomata/blob/main/examples/touch/main.lua)
draws a ring with its number under each finger.

## On-screen buttons

For a game played with actions, let the engine draw buttons and sticks over it: set
[`touch_buttons` and `touch_stick`](game-loop.md#touch-buttons-and-sticks) in `_config()`.
They fire actions, as a gamepad does. A finger on one of them belongs to it until it lifts:
`input.touch` and the mouse don't see it.

`input.touch_overlay_visible()` is true while the player sees them. Use it to name them in
a hint, where `input.mapping_for` would name a key:

```lua
local function jump_hint()
  local is_on_gamepad = input.last_source() == input.SOURCE_GAMEPAD
  if input.touch_overlay_visible() and not is_on_gamepad then return "Tap 1 to jump" end
  return "Press " .. (input.mapping_for(input.BTN1) or "?") .. " to jump"
end
```

Check it each frame: in a browser the buttons can appear while the game runs, and in
`_init` it's always false. It stays true when the player picks up a gamepad, so check
`input.last_source()` too, as above. It's false on native desktop, in `nekomata check`, and
for the buttons the website adds to a game that asks for none.

## Direct keyboard (if you really need it)

Reads single keys, for keys of your own while developing (a debug view, a level skip) and
for games that are only for keyboard and mouse:

```lua
if neko.IS_DEV and input.key_pressed(input.KEY_F1) then
  State.show_debug = not State.show_debug
end
```

- `input.key_pressed(key)`: true in the frame `key` goes down.
- `input.key_held(key)`: true while `key` is held.
- `input.key_released(key)`: true in the frame `key` goes up.

**Use [actions](input.md) for everything else.** Players can't remap a single key in the
pause menu, and a gamepad doesn't fire it.

The keys are the constants `input.KEY_*`:

- letters `A` to `Z`, digits `0` to `9`, function keys `F1` to `F12`;
- `SPACE`, `ENTER`, `ESCAPE`, `TAB`, `BACKSPACE`, `DELETE`;
- arrows: `LEFT`, `RIGHT`, `UP`, `DOWN`;
- modifiers: `LSHIFT`, `RSHIFT`, `LCTRL`, `RCTRL`, `LALT`, `RALT`;
- punctuation: `BACKTICK`, `MINUS`, `EQUAL`, `LBRACKET`, `RBRACKET`, `BACKSLASH`,
  `SEMICOLON`, `APOSTROPHE`, `COMMA`, `PERIOD`, `SLASH`.

The numpad and Insert, Home, End, Page Up and Page Down aren't there.
[Open an issue](https://github.com/nekomata-engine/nekomata/issues/new) or send a pull
request if you need them.

There is no function for single gamepad buttons, on purpose: actions cover them, and
`input.stick` and `input.trigger` [the sticks and triggers](input.md#analog-sticks-and-triggers).
A game that needs more control than that needs a fork of the engine, or another one, such
as Love2D.

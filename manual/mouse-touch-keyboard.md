# Mouse, touch and keyboard

## Mouse

- `input.mouse()` — returns `x, y` for the cursor in game-space pixels (so the
  values line up with `gfx.*` coords regardless of window size or pixel-perfect
  scaling). When the cursor sits over the letterbox bars the values fall outside
  `0..neko.GAME_W` / `0..neko.GAME_H`, so a bounds check is the idiomatic way
  to detect "cursor is off the play area." See
  [`examples/mouse`](https://github.com/nekomata-engine/nekomata/blob/main/examples/mouse/main.lua).
- `input.mouse_delta()` — returns `dx, dy`, how far the mouse moved this frame, in
  game-space pixels: positive to the right and down, with fractions, so slow
  movement on a big window isn't lost. Use it to **steer by movement** (a paddle,
  a dial, a turning view), and `input.mouse()` to point at something. Hold the
  mouse for it with `input.set_mouse_grabbed(true)`: `input.mouse()` then stops at
  the sides of the view, but `input.mouse_delta()` goes on:

  ```lua
  local _, dy = input.mouse_delta()
  State.paddle_y = util.clamp(State.paddle_y + dy, 0, neko.GAME_H)
  ```

  A free mouse has a delta too, until it leaves the window. Like
  `input.mouse_scroll()`, it's per frame: don't multiply it by `dt`, and movement
  during a hitstop isn't kept for later. It returns `0, 0` for what isn't the
  player's hand moving the mouse:
  - the frame the mouse is taken or let go;
  - the pause menu, a script error or another window in front, and the first
    frame after them;
  - a finger on the web, the window changing size, and the first move after
    either;
  - always on Android and in `nekomata check`.
- `input.mouse_over(x, y, w, h)` — true when the cursor is inside the window and
  over the rectangle at `x, y` sized `w` x `h`, in game-space pixels. The
  left/top edges are inside and the right/bottom edges (`x + w`, `y + h`) are
  outside. `input.mouse_over(0, 0, neko.GAME_W, neko.GAME_H)` is true only when
  the cursor is over the play area (not the letterbox bars or outside the
  window). Handy for hover checks on buttons.
- `input.mouse_held(button)` — true while `button` is held.
- `input.mouse_pressed(button)` — true the frame `button` first went down.
- `input.mouse_released(button)` — true the frame `button` first went up.
- `input.mouse_scroll()` — per-frame vertical scroll delta. Returns a number:
  positive when scrolled up this frame, negative when down, `0` when no scroll.
  Works the same on a mouse wheel and on a trackpad two-finger swipe. Match on
  `> 0` / `< 0` rather than `== 1` since trackpads emit fractional values:

  ```lua
  local s = input.mouse_scroll()
  if s > 0 then slot = math.max(1, slot - 1) end
  if s < 0 then slot = math.min(N, slot + 1) end
  ```

- `input.MOUSE_LEFT`, `input.MOUSE_RIGHT`, `input.MOUSE_MIDDLE` — the supported
  buttons.
- `input.touch_overlay_visible()` — true while the player sees the touch
  overlay, the on-screen buttons and sticks from `_config().touch_buttons` and
  `touch_stick`. Use it to name them in a hint, where `input.mapping_for` would
  name a key:

  ```lua
  local function jump_hint()
    local is_on_gamepad = input.last_source() == input.SOURCE_GAMEPAD
    if input.touch_overlay_visible() and not is_on_gamepad then return "Tap 1 to jump" end
    return "Press " .. (input.mapping_for(input.BTN1) or "?") .. " to jump"
  end
  ```

  Check it each frame: in a browser the overlay can appear while the game runs,
  and in `_init` it's always false. It's also false on native desktop, in
  `nekomata check`, and for the buttons the website adds to a game that asks for
  no overlay.
- `input.set_mouse_visible(visible)` — show or hide the OS cursor over the game
  window. Callable from `_init` to hide the cursor before the first frame draws
  (handy for games that render their own cursor sprite).
- `input.mouse_visible()` — true when the OS cursor is currently shown. Reflects
  the latest `set_mouse_visible` call synchronously, so toggling reads
  consistently: `input.set_mouse_visible(not input.mouse_visible())`.
- `input.set_mouse_grabbed(grabbed)` — keep the mouse inside the game view, or
  let it go. For games that aim with the mouse, where a click outside the window
  would switch to another program. While the mouse is held:
  - the OS cursor is hidden, whatever `set_mouse_visible` says, so draw your own;
  - `input.mouse()` follows the movement and stops at the sides of the view, so
    it never reports the letterbox bars.

  The engine lets go in the pause menu, on a script error and while another
  window is in front, and takes the mouse again afterwards, where it was. A reset
  lets go for good. There is nothing to hold on Android.
- `input.mouse_grabbed()` — true while the mouse is held.

  **On the web, the browser decides.** It gives the mouse only on a click or a
  key press, so a call made in `_init` takes effect at the player's next one. Esc
  takes the mouse back and opens the pause menu. Some pages that embed a game
  don't allow it at all. Show a hint while the mouse is free:

  ```lua
  if not input.mouse_grabbed() then
    gfx.text("Click to play", 8, 8, gfx.COLOR_WHITE)
  end
  ```

## Direct keyboard (if you really need it)

For dev hotkeys (toggling debug overlays, screenshotting, F-key shortcuts) and
for keyboard-and-mouse-only games, you can read raw keyboard state by key:

- `input.key_pressed(key)` — true the frame `key` first went down.
- `input.key_held(key)` — true while `key` is held.
- `input.key_released(key)` — true the frame `key` first went up.

```lua
if neko.IS_DEV and input.key_pressed(input.KEY_F1) then
  State.show_debug = not State.show_debug
end
```

**Use sparingly for gameplay.** These bypass the action/keymap system on
purpose, meaning they don't honor the player's pause-menu key remaps and they
don't fire from a gamepad. Anything a player should be able to remap, or that a
controller player needs to reach, belongs on `input.held` / `input.pressed` /
`input.released` with an abstract action.

Available constants (all `input.KEY_*`): letters `A`–`Z`, digits `0`–`9`,
function keys `F1`–`F12`, `SPACE`, `ENTER`, `ESCAPE`, `TAB`, `BACKSPACE`,
`DELETE`, arrows (`LEFT`, `RIGHT`, `UP`, `DOWN`), modifiers (`LSHIFT`, `RSHIFT`,
`LCTRL`, `RCTRL`, `LALT`, `RALT`), and punctuation (`BACKTICK`, `MINUS`,
`EQUAL`, `LBRACKET`, `RBRACKET`, `BACKSLASH`, `SEMICOLON`, `APOSTROPHE`,
`COMMA`, `PERIOD`, `SLASH`). Numpad and the navigation cluster
(Insert/Home/End/PgUp/PgDn) aren't exposed.
[Open an issue](https://github.com/nekomata-engine/nekomata/issues/new) or submit a PR
if you need them.

Raw gamepad reads (individual face buttons by index) are intentionally not
exposed; the sticks and triggers come through `input.stick` and
`input.trigger`. The abstract `input.held(input.BTN1)` family
covers gamepad input; if you need finer-grained control than that, you've likely
outgrown Nekomata. Fork the engine or use Love2D!

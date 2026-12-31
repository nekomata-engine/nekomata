# Input

Reads **actions**, such as `input.LEFT` or `input.BTN1`, instead of single keys.
Each action has a key, a gamepad button and, for the directions, the left stick, so
one line of code covers them all, and players can remap them in the pause menu.

```lua
function _init()
  State = { x = 160, y = 90, shots = 0 }
end

function _update(dt)
  if input.held(input.LEFT) then State.x = State.x - 80 * dt end
  if input.held(input.RIGHT) then State.x = State.x + 80 * dt end
  if input.pressed(input.BTN1) then State.shots = State.shots + 1 end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.circ_fill(State.x, State.y, 6, gfx.COLOR_GREEN)
  gfx.text("Shots: " .. State.shots, 8, 8, gfx.COLOR_WHITE)
end
```

- `input.pressed(action)`: true only in the frame the action goes down. Use it for
  one-shot actions: fire, jump, a menu choice.
- `input.held(action)`: true while the action is held. Use it for movement, for
  charging, or for "hold to skip".
- `input.released(action)`: true only in the frame the action goes up. Use it to
  charge and release, as in a slingshot.
- `input.mapping_for(action)` and `input.last_source()`: what to call an action's
  button in a hint. See [Control glyphs](#control-glyphs-source-aware).

## Actions

| Action   | Keyboard | Gamepad                                    |
| -------- | -------- | ------------------------------------------ |
| `LEFT`   | A        | dpad left / left stick left                |
| `RIGHT`  | D        | dpad right / left stick right              |
| `UP`     | W        | dpad up / left stick up                    |
| `DOWN`   | S        | dpad down / left stick down                |
| `BTN1`   | J        | south face (Xbox A, PS Cross)              |
| `BTN2`   | K        | east face (Xbox B, PS Circle)              |
| `BTN3`   | L        | north face (Xbox Y, PS Triangle, Switch X) |
| `BTN4`   | ;        | west face (Xbox X, PS Square, Switch Y)    |
| `L1`     | U        | left bumper (Xbox LB, PS L1, Switch L)     |
| `L2`     | 7        | left trigger (Xbox LT, PS L2, Switch ZL)   |
| `R1`     | O        | right bumper (Xbox RB, PS R1, Switch R)    |
| `R2`     | 9        | right trigger (Xbox RT, PS R2, Switch ZR)  |
| `SELECT` | Tab      | Select (Xbox View, PS Share, Switch -)     |

- `BTN1` confirms and `BTN2` cancels on every kind of gamepad.
- Each key and each gamepad button fires exactly one action, and each action has one
  default key. To change them, see [Default bindings](#default-bindings).
- Any connected gamepad fires every action, also one connected while the game runs.
  A Steam Deck's own controls and an external gamepad both work.
- Start opens the pause menu and is never an action. Guide and the stick clicks fire
  nothing.
- The arrow keys fire no action: on a keyboard they are
  [stick 2](#analog-sticks-and-triggers). They also move through the pause menu.
- A stick fires a direction once, in the frame it is tilted past the deadzone, and
  releases it in the frame it falls back inside.
- `L2` and `R2` go down once an analog trigger is pulled halfway (0.5), and up when it
  falls back under. Where a platform reports no analog trigger, they follow the
  platform's own press point.

**Nintendo Switch gamepads swap two buttons.** `BTN1` fires from the A button (east)
and `BTN2` from the B button (south), so A confirms and B cancels, as in Nintendo's
own games. `BTN3`, `BTN4` and the shoulder buttons stay in place, and so do actions
bound in [`default_pad`](#default-bindings) or remapped by the player. The gamepad's
name tells the engine when to swap. Your code doesn't change.

## Control glyphs (source-aware)

For hints that fit the device the player is using:

```lua
local btn = input.mapping_for(input.BTN1) or "?"
gfx.text("Press " .. btn .. " to jump", 10, 10, gfx.COLOR_WHITE)
```

- `input.mapping_for(action)`: the name of the action's key or button on the device
  used last, as text. For `BTN1` that is `"J"` on a keyboard, `"A"` on an Xbox gamepad,
  `"Cross"` on a PlayStation one and `"A"` on a Switch one. It follows your
  [default bindings](#default-bindings) and the player's remaps. It returns `nil` for
  an unknown action, and for one without a key or button there, which is rare: another
  action has taken its key.
- `input.last_source()`: the kind of device that fired an action last,
  `input.SOURCE_KEYBOARD` (`"keyboard"`) or `input.SOURCE_GAMEPAD` (`"gamepad"`). Keys
  that fire no action, such as Esc and Enter, don't change it. Holding an arrow key
  (stick 2) counts as keyboard input.

For players on a touch screen, see
[`input.touch_overlay_visible`](mouse-touch-keyboard.md#touch).

## Analog sticks and triggers

```lua
function _init()
  State = { x = 160, y = 90 }
end

function _update(dt)
  local x, y = input.stick(1)
  local speed = 60 + 60 * input.trigger(2) -- R2 is the accelerator
  State.x = State.x + x * speed * dt
  State.y = State.y + y * speed * dt
end
```

- `input.stick(n)`: stick `n` as `x, y`, each in `-1..1`. 1 is the left stick, 2 the
  right one, and y grows down. A stick at rest reads exactly `0, 0`: the engine leaves
  out a round deadzone in the middle and rescales the rest, so small tilts start from
  zero.
- `input.trigger(n)`: trigger `n`, from `0` (released) to `1` (fully pulled). 1 is the
  left trigger (L2), 2 the right one (R2). A game that only wants buttons never needs
  it: use `input.held(input.L2)`.

Any other `n` is an argument error. With several gamepads, both read the one used
last, which is also the one that names the glyphs.

**Without a gamepad.** When the last source isn't a gamepad:

- Stick 1 reads the held direction actions (WASD or the touch d-pad), and stick 2 the
  held arrow keys. Each axis is 0 or ±1, and a diagonal has length 1. An arrow key
  bound to an action, by `default_keys` or by the player, stops feeding stick 2.
- A trigger reads `1` while its action, `L2` or `R2`, is held, and `0` otherwise.

To tell a real gamepad apart, check `input.last_source() == input.SOURCE_GAMEPAD`.

**On a touch screen**, [`touch_stick`](game-loop.md#touch-buttons-and-sticks) in
`_config()` adds a left stick, a right stick or both. A finger on the left one drives
stick 1, and one on the right one stick 2, whatever the last source is. Without the
right one, stick 2 reads `0, 0` on touch.

**Triggers on a gamepad** read the physical trigger, whatever `L2` and `R2` are bound
to. Some gamepads report their triggers as buttons: those read `0` or `1`. So does
every gamepad where the platform reports no analog trigger: in web browsers, and on
Android until the gamepad's first motion event.

## Several players

`pressed`, `held`, `released`, `mapping_for`, `last_source`, `stick` and `trigger` take
an optional **player** as their last argument, 1 to 4. With it they read only that
player's device. Without it, or with `nil`, they read anyone's.

```lua
function _init()
  State = { fighters = { { x = 100 }, { x = 220 } } }
end

function _update(dt)
  for player, fighter in ipairs(State.fighters) do
    if input.held(input.LEFT, player) then fighter.x = fighter.x - 80 * dt end
    if input.held(input.RIGHT, player) then fighter.x = fighter.x + 80 * dt end
  end
end
```

The keyboard, the touch overlay and each gamepad are one device each. A device that
belongs to nobody **joins** the first time it presses an action. It becomes the lowest
free player number, and that press already counts as the player's. A gamepad nobody
touches never takes a number.

- `input.joined(player)`: true while that player has a device.
- `input.clear_players()`: frees every number. Call it as a join screen opens, or
  whoever worked your title screen keeps a number the match needs. Each device joins
  again on its next press. A button already held doesn't count.

For a player who hasn't joined, buttons read `false`, sticks and triggers `0`, and
`mapping_for` and `last_source` `nil`. A player number that isn't a whole number from
1 to 4 is an argument error.

- **Leave the player out in single-player code.** Otherwise someone who starts on the
  keyboard and picks up a gamepad becomes player 2. A character that keeps its number
  in a field can serve both: `input.held(input.LEFT, self.player)` reads anyone while
  `self.player` is `nil`.
- **A gamepad that disconnects frees its number.** The next device to join takes the
  lowest free one, so a player who reconnects gets their number back on their first
  press. If several drop at once, they get numbers in the order they press. The game
  keeps running: check `input.joined` to pause it.
- Presses in the pause menu join nobody. A reset frees every number, and live reload
  keeps them.
- All players share the key and gamepad remaps.
- The arrow keys, the right stick and the right touch stick fire no action, so a
  device can't join with them.
- A player on the touch overlay reads as `input.SOURCE_KEYBOARD`.
- Two people on one keyboard need
  [raw keys](mouse-touch-keyboard.md#direct-keyboard-if-you-really-need-it).

[`examples/versus.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/versus.lua)
is a two-player game with a join screen.

## Default bindings

If another layout than [the table above](#actions) suits your game better, set it in
`_config()`. A twin-stick shooter might move with WASD and fire with I, J, K and L:

```lua
function _config()
  return {
    default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "I", BTN4 = "J" },
    default_pad = { L2 = "R2", R2 = "L2" },
  }
end
```

Each field is a table from an action's name (`LEFT` to `SELECT`, as in the table) to
the name of a key or a gamepad button:

- **Keys:** `"A"` to `"Z"`, `"0"` to `"9"`, `"Left"`, `"Right"`, `"Up"`,
  `"Down"`, `"Space"`, `"Tab"`, `"Period"`, `"Comma"`, `"Slash"`,
  `"Apostrophe"`, `"Semicolon"`, `"Minus"`, `"Equal"`, `"LeftBracket"`,
  `"RightBracket"`, `"Backslash"`, `"Backtick"`, `"Insert"`, `"Home"`, `"End"`,
  `"PageUp"`, `"PageDown"`.
- **Buttons:** `"FaceDown"`, `"FaceRight"`, `"FaceUp"`, `"FaceLeft"`,
  `"DpadLeft"`, `"DpadRight"`, `"DpadUp"`, `"DpadDown"`, `"L1"`, `"L2"`,
  `"R1"`, `"R2"`, `"Select"`.

How they combine with the rest:

- **The player's choice comes first.** For each action, the player's remap is used,
  then your default, then the engine's. Resetting the remaps in the pause menu returns
  to your defaults. Your defaults are never saved with the player's remaps, so a new
  version of the game can change them.
- **One key fires one action.** With `BTN1 = "K"`, K no longer fires `BTN2`. An
  action that loses its key this way has none until you give it another. Gamepad
  buttons work the same way.
- **Buttons are places on the gamepad.** An action in `default_pad` fires from the
  same place on every gamepad. `BTN1` and `BTN2` keep their Nintendo swap only if you
  leave them out.
- **An arrow key in `default_keys`** fires its action, and stops feeding stick 2
  and moving through the pause menu.
- **P also opens the pause menu**, so an action on P opens the menu too, unless
  you set `pause_menu = false`.

A mistake is reported and skipped:

- a name that doesn't exist;
- a key or button players can't bind (F-keys, Enter, Start, stick clicks);
- one key given to two actions, where the first action in the table keeps it.

A layout that leaves `BTN1` or `BTN2` without a key or a button is reported too, because
the pause menu confirms and goes back with them.
[`nekomata check`](coding-agents.md#how-agents-check-their-work) fails on all of these.

## Action names

Configure Keys, Configure Gamepad and Test Input in the pause menu call the
actions `LEFT`, `BTN1` or `L1`, and list all 13. Tell players what the actions do
in your game with `action_names` in `_config()`, a table from an action's name to
yours:

```lua
function _config()
  return {
    default_keys = { L1 = "D", L2 = "F", R2 = "J", R1 = "K", BTN1 = "Space", BTN2 = "X" },
    action_names = {
      L1 = "Left arm",
      L2 = "Left leg",
      R1 = "Right arm",
      R2 = "Right leg",
      BTN1 = "Start",
    },
  }
end
```

Configure Keys now asks "Press key for: Left arm", and is done after the actions
you named.

- **An action you leave out is hidden** from the three screens. To keep one under
  its own name, list it: `SELECT = "SELECT"`. `BTN1` and `BTN2` always show,
  because the pause menu needs them.
- **Only the screens change.** A hidden action still works, and your code still
  reads `input.L1`. The player's remaps are saved under the actions' own names, so
  you can rename or hide an action in a new version without losing them. A hidden
  action's remap gives up its key or button when the player binds it to an action
  they can see.
- **Keep names short.** At the default 320x180, names of up to about 12 characters
  fit when all 13 actions show. A name too long for the screen ends in "…".

A mistake is reported and skipped: an action that doesn't exist, or a name that
isn't a line of text, in which case the action shows under its own name.
`nekomata check` fails on both.

## When a gamepad does nothing

**On desktop**, nekomata needs a button mapping for each gamepad model. When a connected
one has none, the terminal shows `gamepad 0 ('…') has no button mapping`, with a GUID.
[Open an issue](https://github.com/nekomata-engine/nekomata/issues/new) with that line
to get the gamepad added.

**In a browser**, press any button once the page is open: browsers hide a gamepad until
it is used. If the game still gets no input and the browser is a Flatpak, the browser
may not be allowed to look for gamepads. For Chromium, run this, then quit it and open
it again:

```sh
flatpak --user override --filesystem=/run/udev:ro org.chromium.Chromium
```

**Steam Deck in Desktop Mode.** The Deck's controls act as a mouse and keyboard.
Hold its menu button (≡) for about a second to switch them to gamepad mode, before
you start the game: ≡ is also Start, which opens the pause menu. Hold it again to
switch back. A custom desktop layout in Steam can stop the switch from working.

**Steam Controller (2026) on Linux without Steam.** It starts as a keyboard and
mouse. Hold its menu button (≡) for about half a second to switch it to gamepad
mode, before you launch the game: the hold also sends Escape and Start, which open
the pause menu. L2 and R2 are on or off, with no half pull.

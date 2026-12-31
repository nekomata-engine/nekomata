# Input

Abstract input actions. Each action is a union over keyboard, gamepad buttons,
and the left analog stick; any connected gamepad fires every action, so the
Steam Deck's built-in pad and an external pad both work, and hot-swapping is
transparent. For a game two or more people play on one machine, see
[Several players](#several-players).

- `input.pressed(action)` — true only the frame the action first went down. Use
  for one-shot actions (fire, jump, menu select).
- `input.held(action)` — true while the action is held. Use for movement,
  charging meters, "hold to skip" prompts.
- `input.released(action)` — true only the frame the action first went up. Use
  for charge-and-release mechanics (jump-on-release, slingshot pull-back).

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

`BTN1`–`BTN4` are abstract action buttons: `BTN1` confirms and `BTN2` cancels on
every controller family. Each key and each gamepad button fires exactly one
action, and each action has one default key. Start opens the pause menu and is
never an action; Guide and the stick clicks fire nothing. The arrow keys fire no
action either: on keyboard they are stick 2 (see `input.stick` below), and they
also move through the pause menu.

**When a gamepad does nothing.** On desktop, nekomata needs a button mapping for
each gamepad model. When a connected one has none, the terminal shows
`gamepad 0 ('…') has no button mapping`, with a GUID: open an issue with that line
to get the gamepad added.

**Steam Controller (2026) on Linux without Steam.** It starts as a keyboard and
mouse. Hold its menu button (≡) for about half a second to switch it to gamepad
mode, before you launch the game: the hold also sends Escape and Start, which open
the pause menu. L2 and R2 are on or off, with no half pull.

**Steam Deck in Desktop Mode.** The Deck's controls act as a mouse and keyboard.
Hold its menu button (≡) for about a second to switch them to gamepad mode, before
you start the game: ≡ is also Start, which opens the pause menu. Hold it again to
switch back. A custom desktop layout in Steam can stop the switch from working.

For a web game in a browser, press any button once the page is open: browsers hide
a gamepad until it is used. If the game still gets no input and the browser is a
Flatpak, the browser may not be allowed to look for gamepads. For Chromium, run
this, then quit it and open it again:

```sh
flatpak --user override --filesystem=/run/udev:ro org.chromium.Chromium
```

**Nintendo Switch face-button swap.** When a Switch pad is connected, BTN1 fires
from the A button (east face) and BTN2 from the B button (south face), matching
Nintendo's "A confirms, B cancels" convention. BTN3, BTN4 and the shoulder
buttons are unchanged, and so are actions bound in
[`default_pad`](#default-bindings) or remapped by the player. The swap is automatic
via `GetGamepadName`; from your game's
perspective `input.pressed(input.BTN1)` still means "primary action."

`input.pressed` and `input.released` are edge-detected across keyboard, gamepad
buttons, and analog sticks. Tilting the stick past the deadzone fires a single
press the frame it crosses; releasing fires the frame it falls back inside.
`L2` and `R2` work the same way on an analog trigger: they go down once it is
pulled halfway (0.5) and up when it falls back under, except on a platform
without an analog trigger axis (see `input.trigger` below).

## Default bindings

The table above is what every game starts with. If another layout suits your game
better, set it in `_config()`: a twin-stick shooter might move with WASD and fire
with I, J, K and L.

```lua
function _config()
  return {
    default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "I", BTN4 = "J" },
    default_pad = { L2 = "R2", R2 = "L2" },
  }
end
```

Each field is a table from an action's name (`LEFT` … `SELECT`, as in the table
above) to the name of a key or a gamepad button:

- **Keys:** `"A"` to `"Z"`, `"0"` to `"9"`, `"Left"`, `"Right"`, `"Up"`,
  `"Down"`, `"Space"`, `"Tab"`, `"Period"`, `"Comma"`, `"Slash"`,
  `"Apostrophe"`, `"Semicolon"`, `"Minus"`, `"Equal"`, `"LeftBracket"`,
  `"RightBracket"`, `"Backslash"`, `"Backtick"`, `"Insert"`, `"Home"`, `"End"`,
  `"PageUp"`, `"PageDown"`.
- **Buttons:** `"FaceDown"`, `"FaceRight"`, `"FaceUp"`, `"FaceLeft"`,
  `"DpadLeft"`, `"DpadRight"`, `"DpadUp"`, `"DpadDown"`, `"L1"`, `"L2"`,
  `"R1"`, `"R2"`, `"Select"`.

How they combine with the rest:

- **The player has the last word.** For each action, the player's remap comes
  first, then your default, then the engine's. Resetting the remaps in the pause
  menu returns to your defaults. Your defaults are never saved with the player's
  remaps, so a new version of the game can change them.
- **One key fires one action.** With `BTN1 = "K"`, K no longer fires `BTN2`. An
  action that loses its key this way has none until you give it another. Gamepad
  buttons work the same way.
- **Buttons are places on the gamepad**, so an action in `default_pad` fires from
  the same place on every gamepad. `BTN1` and `BTN2` keep their Nintendo swap
  only if you leave them out.
- **An arrow key in `default_keys`** fires its action, and stops feeding stick 2
  and moving through the pause menu.
- **P also opens the pause menu**, so an action on P opens the menu too, unless
  you set `pause_menu = false`.
- **`input.trigger(n)` reads the physical trigger** on a gamepad: with `L2` and
  `R2` swapped as above, `input.trigger(1)` still reads the left one.

A mistake is reported and skipped: a name that doesn't exist, a key or button
players can't bind (F-keys, Enter, Start, stick clicks), or one key given to two
actions, where the first action in the table above keeps it. A layout that leaves
`BTN1` or `BTN2` without a key or a button is reported too, because the pause menu
confirms and goes back with them. [`nekomata check`](connections.md#nekomata-check) fails on
all of these.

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
  because the pause menu confirms and goes back with them.
- **Only the screens change.** A hidden action still works, and your code still
  reads `input.L1`. The player's remaps are saved under the actions' own names, so
  you can rename or hide an action in a new version without losing them. A hidden
  action's remap gives up its key or button when the player binds it to an action
  they can see.
- **Keep names short.** At the default 320x180, names of up to about 12 characters
  fit when all 13 actions show. A name too long for the screen ends in "…".

A mistake is reported and skipped: an action that doesn't exist, or a name that
isn't a line of text, in which case the action shows under its own name.
[`nekomata check`](connections.md#nekomata-check) fails on both.

## Control glyphs (source-aware)

For UI prompts that adapt to the device the player is using:

- `input.mapping_for(action)`: string label of the active source's primary
  binding for `action` (e.g. `"J"` on keyboard, `"A"` on Xbox, `"Cross"` on
  PlayStation, `"A"` on Switch since Nintendo swaps BTN1 to its A button).
  Gamepad family is auto-detected via `GetGamepadName`. Follows the game's
  [default bindings](#default-bindings) and any remap the player has set in the
  pause menu. Returns `nil` if `action` is unknown or the active source has no
  binding for it (rare; only when another action has taken its key).
- `input.last_source()`: string `"keyboard"` or `"gamepad"`, the source that
  most recently fired any bound action. Switches only when a _bound_ input
  fires, so menu keys (Esc/Enter) and idle activity don't flip it. Holding an
  arrow key (stick 2 on keyboard) counts as keyboard input.
- `input.SOURCE_KEYBOARD`, `input.SOURCE_GAMEPAD`: the corresponding string
  constants for comparing against `last_source()`.

```lua
local btn = input.mapping_for(input.BTN1) or "?"
gfx.text("Press " .. btn .. " to jump", 10, 10, gfx.COLOR_WHITE)
```

## Analog sticks and triggers

- `input.stick(n)` — returns `x, y` in `-1..1` for stick `n` (1 = left, 2 =
  right; y grows down). A radial deadzone makes a resting stick read exactly
  `0, 0`, and the range past it is rescaled so small tilts start from zero. It
  reads the most recently active pad, the one that drives the glyphs. When the
  last source isn't a pad, stick 1 reads the held direction actions (WASD or the
  touch d-pad) and stick 2 the held arrow keys, each as ±1 per axis with
  diagonals normalised to length 1. On touch, `touch_stick` in `_config()` adds
  a touch stick for either one: a finger on the left one drives stick 1, and one
  on the right one stick 2, whatever the last source. Without the right one,
  stick 2 reads `0, 0` on touch. An arrow key bound to an action, by the player in the pause menu or
  by the game's `default_keys`, stops feeding stick 2. Check `input.last_source() == input.SOURCE_GAMEPAD` to tell a
  real pad apart.
  Any `n` other than 1 or 2 is an argument error.
- `input.trigger(n)` — returns trigger `n` (1 = left/L2, 2 = right/R2) as a
  number in `0..1`, from released to fully pulled. A game that only wants
  buttons never needs it: `input.held(input.L2)` fires from half pulled. Pads
  that report their triggers as buttons read `0` or `1`, and so does every pad
  where the platform reports no analog trigger axis (web browsers, Android
  before the pad's first motion event); there `L2`/`R2` fire at the platform's
  own press point rather than at half pull. It reads the physical trigger of the
  most recently active pad, whatever `L2` and `R2` are bound to; when the last source isn't a pad, it reads `1` while the `L2`/`R2` action
  is held (keyboard or touch) and `0` otherwise. Any `n` other than 1 or 2 is an
  argument error.

## Several players

`pressed`, `held`, `released`, `mapping_for`, `last_source`, `stick` and
`trigger` take an optional **player** as their last argument, 1 to 4. With it
they read only that player's device; without it, or with `nil`, they read
anyone's.

```lua
function _update(dt)
  for player = 1, 2 do
    local fighter = State.fighters[player]
    if input.held(input.LEFT, player) then fighter:walk(-1, dt) end
    if input.pressed(input.BTN1, player) then fighter:punch() end
  end
end
```

The keyboard, the touch overlay and each gamepad are one device each. A device
that belongs to nobody **joins** the first time it presses an action: it becomes
the lowest free player number, and that press already counts as the player's. A
gamepad nobody touches never takes a number.

- `input.joined(player)` — true while that player has a device.
- `input.clear_players()` — frees every number. Call it as a join screen opens,
  or whoever worked your title screen keeps a number the match needs. Each device
  joins again on its next press; a button already held doesn't count.

A player who hasn't joined holds nothing: buttons read `false`, sticks and
triggers `0`, `mapping_for` and `last_source` `nil`. A player number that isn't a
whole number from 1 to 4 is an argument error.

- **Leave the player out in single-player code.** Someone who starts on the
  keyboard and picks up a gamepad becomes player 2. A character that keeps its
  number in a field can serve both: `input.held(input.LEFT, self.player)` reads
  anyone while `self.player` is `nil`.
- **A gamepad that disconnects frees its number**, and the next device to join
  takes the lowest free one, so a player who reconnects gets their number back on
  their first press. If several drop at once, they get numbers in the order they
  press. The game keeps running: check `input.joined` to pause it.
- Presses in the pause menu join nobody, a reset frees every number, and live
  reload keeps them.
- Key and gamepad remaps are shared by all players.
- The arrow keys, the right stick and the right touch stick fire no action, so a device
  can't join with them.
- A player on the touch overlay reads as `input.SOURCE_KEYBOARD`.
- Two people on one keyboard need [raw keys](mouse-touch-keyboard.md#direct-keyboard-if-you-really-need-it).

[`examples/versus.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/versus.lua)
is a two-player game with a join screen.

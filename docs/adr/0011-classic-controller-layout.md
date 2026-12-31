# 11. Classic controller layout: 13 actions, analog sticks and triggers

Date: 2026-12-11

## Status

Accepted.

## Context

nekomata had seven actions in the Pico-8 style: four directions and
`BTN1`–`BTN3`. To fill a modern pad with seven actions, several buttons
shared one: south and LB both fired `BTN1`, east and RB fired `BTN2`,
and north and west both fired `BTN3`. The engine read no analog values.
rlyrvra/usagi added `BTN4`–`BTN6`, and after discussing it with zeafy we
concluded that nekomata needs the classic layout: two sticks, four face
buttons, L1/L2, R1/R2, Start and Select. This replaces the seven-action
model that ADR 0007's batch-4 amendment assumed. Start stays as that
amendment left it, belonging to the engine.

## Decision

- **Thirteen actions:** `LEFT` `RIGHT` `UP` `DOWN`, `BTN1`–`BTN4`, `L1`
  `L2` `R1` `R2`, and `SELECT`.
- **Face buttons keep semantic names**, not printed labels. `BTN1`
  confirms and `BTN2` cancels on every controller family, so on Switch
  they still swap south and east. `BTN3` is north and `BTN4` is west on
  every family, with no swap. A label name such as `A` or `Y` would
  point at different places on Xbox and Switch pads.
- **Start isn't an action.** It opens the pause menu and games can't
  read it. Games that want their own options add pause menu rows
  through `neko.menu_item`.
- **One button fires one action.** LB and RB stop firing `BTN1` and
  `BTN2`, and west stops firing `BTN3`. This is a `feat!`, and the
  changelog carries a migration note.
- **Analog input:**
  - `input.stick(n)` returns `x, y` in `-1..1` for stick 1 or 2, after
    a radial deadzone.
  - `input.trigger(n)` returns `0..1` for L2 or R2. The `L2`/`R2`
    actions fire past 0.5.
  - The left stick also keeps firing the direction actions.
  - On keyboard and touch, stick 1 reads the direction actions as ±1
    (diagonals normalised), and a trigger reads 1 while its action is
    held. Stick 2 reads the arrow keys the same way, so twin-stick games
    move with WASD and aim with the arrows; touch has no arrows, so
    there it reads `0, 0`. The arrows fire no action and aren't
    remappable, a held arrow switches the source to the keyboard, and an
    arrow the player binds to an action stops feeding stick 2. The
    arrows also move through the pause menu.
  - There is no on-screen virtual stick.
- **Keyboard defaults: one key per action**, for the same reason one
  button fires one action. The directions are WASD, `BTN1`–`BTN4` are
  J, K, L and `;`, `L1` U, `L2` 7, `R1` O, `R2` 9 and `SELECT` Tab:
  the right hand's home row is the face buttons and the keys above it
  the shoulders. The arrows, Z/X/C/V, Q/E, I and 1/3 fire nothing.
- **Remapping covers every action.** The gamepad buttons players can
  bind now include west, LB, RB, LT, RT and Select. Start, Guide and
  the stick clicks stay reserved; a stick click undoes the last Pad
  Config capture, since Select is no longer free for it.
- **Touch overlay:** the new actions are valid `touch_buttons` entries.
  `BTN1`–`BTN4` form a face diamond, `L1`/`R1` sit in the top corners
  with `L2`/`R2` just inside them, and `SELECT` sits next to the pause
  button. The default list doesn't change.

## Considered Options

- **Positional names** (`SOUTH` `EAST` `WEST` `NORTH`): rejected. They
  are unambiguous, but they drop the idea of a confirm button that
  works on every controller family.
- **Letting games read Start**, either always or through a `_config()`
  opt-in: rejected. The pause menu is reachable the same way in every
  game, and `neko.menu_item` already covers game-specific options.
- **Digital triggers only**: rejected. Reading the trigger's analog
  value costs one function, and it gives throttle and charge mechanics.
  Pads with digital triggers read exactly 0 or 1.

## Amendment, 2026-12-14 (touch stick, #127)

The decision said touch reads stick 2 as `0, 0` and has no on-screen
virtual stick. Nobody weighed that: the touch spec (#117) never covered
analog input, so `0, 0` was only a safe default. On a phone, a
twin-stick or free-aim game had no way to aim except by reading
`input.touch` itself.

- **The touch stick drives stick 2.** A game opts in with
  `_config().touch_stick = true`. The overlay exists when
  `touch_buttons` is non-empty or `touch_stick` is set, so a game with
  only the stick still gets the pause button.
- **It floats in the right half.** A finger that lands at
  `x ≥ window_w / 2` and not on an overlay button becomes the stick's
  centre, in either orientation. Overlay buttons take priority, so their
  layout doesn't change. One finger drives the stick; while it's held,
  other fingers in the zone are ordinary touch points.
- **Reading:** full deflection is a drag of 0.12 of the window's short
  side from the centre. The offset over that radius is clamped to
  length 1, then goes through the same radial deadzone as a pad stick.
  The centre stays where the finger landed; dragging further clamps.
- **While held, it wins:** `input.stick(2)` reads the touch stick
  whatever the input source. `input.last_source()` doesn't change, the
  same as for overlay buttons.
- **Its finger is swallowed:** like a finger on an overlay button, it's
  absent from `input.touch` and the mouse.
- **Look:** while held it draws a base the size of the radius and a knob
  under the finger. Images named `touch_STICK` and `touch_KNOB` replace
  them, stretched to fit. Nothing is drawn while no finger holds it.
- **Pause menu:** while the menu is open, the stick doesn't start and
  stick 2 reads `0, 0`. A stick finger still down when the menu closes
  stays swallowed until it lifts.

Stick 1 stays on the d-pad: touch has no analog stick 1, because the
d-pad also fires the direction actions and moves through the pause
menu. A `"touch"` input source is out of scope too: it would change the
pause menu's hint labels and the `input.SOURCE_*` constants.

Options rejected for placement: a fixed base where the face diamond is,
which forces the diamond somewhere else in a layout already tight in
portrait; and dropping the diamond while the stick is on, which takes
BTN1–4 away from games that need both.

## Amendment, 2026-12-28 (default bindings, #514)

The decision gave every game the same bindings, and only the player could
change them. A game whose layout doesn't suit them had to send every
player through the pause menu.

- **A game sets its own in `_config()`**, the only project config (ADR
  0008): `default_keys` and `default_pad`, from action names to the names
  the saved remaps use. They are strings because physical gamepad buttons
  have no `input.*` constants, and two fields because players remap the
  keyboard and the gamepad apart too.
- **Three layers:** the player's remap, then the game's default, then the
  engine's. A layer takes its keys from every layer under it, and an
  action that loses its key has none: one key still fires one action.
- **A game default is a physical button**, like a remap, so it isn't
  swapped on Nintendo pads.
- **Only remaps are saved.** An empty remap file means the game's
  defaults, so a reset returns to them and a later version of the game
  can change them.
- **The keys and buttons a player can't bind stay out of reach** for the
  game too: Start still belongs to the engine.

## Amendment, 2026-12-30 (action names, #644)

The remapping screens asked every player for all 13 actions by the
engine's names, which say nothing about the game.

- **A game names its actions in `_config()`**: `action_names`, from action
  names to its own. It changes only the pause menu's input screens;
  `input.*`, the default bindings and the saved remaps keep the engine's
  names, so a renamed action keeps its remap.
- **An action it leaves out is hidden** there, with no second field for
  hiding: a game that names some and wants the rest shown lists them under
  their own names. `BTN1` and `BTN2` always show, because the pause menu
  is worked with them.
- **A hidden action's remap never refuses a key.** It gives the key up when
  a capture that took it is finished.
- **A name too long for the screen is cut** with an ellipsis rather than
  refused: what fits depends on the game's resolution. The key or button
  beside it always shows whole.
- **The capture still goes through every shown action.** Picking one from
  the list to change it alone would help every game, but changes how the
  screens work, so it is left for a ticket of its own.

## Amendment, 2026-12-31 (a touch stick for moving, #676)

The last amendment kept touch's stick 1 on the d-pad. Played on a phone,
that is awkward for a flight, a race or a first-person walk: the thumb
lifts from one arrow to the next, and there is no gentle turn. So touch
gets the left stick too.

- **`touch_stick` names the sticks:** `"left"`, `"right"` or `"both"`.
  `true` still means the right one.
- **The left stick is stick 1, and fires the directions** where a
  gamepad's left stick would, so a game that only reads the direction
  actions plays with it unchanged.
- **It replaces the d-pad.** Both would stand under the same thumb.
  Directions in `touch_buttons` get no button.
- **It floats in the left half**, by the rules of the right one: radius,
  deadzone, a centre that stays, its own finger, skins.
- **A faint ring shows it at rest,** where the d-pad would be. The right
  stick still draws nothing at rest, so games that have it look the same.
- **In the pause menu it rests**, and its ring is hidden. The menu is then
  used by tapping its rows, as in any game without a touch d-pad.

Options rejected: a config field of its own (two names for one kind of
thing), a stick at a fixed place (the thumb has to find it without
looking), and a centre that follows the thumb past the edge, which can
still come if turning back proves slow.

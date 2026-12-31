//! Abstract input actions. User Lua references actions via `input.LEFT`
//! etc. (integer IDs); at runtime each action is a union over keyboard
//! keys, gamepad buttons, and analog-stick directions. Adding a binding
//! only requires extending the `BINDINGS` table.
//!
//! Input is sampled into an `InputState` snapshot once per frame and
//! shared with the Lua side via `Rc<Cell<InputState>>`. That lets a
//! single closure registration cover every Lua callback (`_init`,
//! `_update`, `_draw`) without per-frame `lua.scope` rewiring, and
//! lets the closures sit alongside `gfx.*` in `_draw` without fighting
//! the `&mut RaylibHandle` borrow that `begin_texture_mode` holds.
//!
//! The snapshot is everyone's input together. What each **player** does
//! apart is in `crate::players`, refreshed from the same frame.

use crate::bindings::Bindings;
use crate::controller::{self, ControllerFrame};
use crate::touch::{MAX_TOUCHES, RawTouch, TouchFrame, TouchPoint};
use crate::touch_overlay::OverlayPresses;
use sola_raylib::prelude::*;

// Action IDs. Stable integers; `setup_api` exposes these as `input.LEFT`
// etc. on the Lua side.
pub const ACTION_LEFT: u32 = 1;
pub const ACTION_RIGHT: u32 = 2;
pub const ACTION_UP: u32 = 3;
pub const ACTION_DOWN: u32 = 4;
pub const ACTION_BTN1: u32 = 5;
pub const ACTION_BTN2: u32 = 6;
pub const ACTION_BTN3: u32 = 7;
pub const ACTION_BTN4: u32 = 8;
pub const ACTION_L1: u32 = 9;
pub const ACTION_L2: u32 = 10;
pub const ACTION_R1: u32 = 11;
pub const ACTION_R2: u32 = 12;
pub const ACTION_SELECT: u32 = 13;

/// `action`'s bit in an action bitmask (bit `i` = action `i + 1`).
pub const fn action_bit(action: u32) -> u32 {
    1 << (action - 1)
}

// Mouse button IDs. Values match raylib's `MouseButton` enum so we can
// cast straight through; `setup_api` exposes them as `input.MOUSE_LEFT`
// / `input.MOUSE_RIGHT` / `input.MOUSE_MIDDLE` on the Lua side.
pub const MOUSE_LEFT: u32 = 0;
pub const MOUSE_RIGHT: u32 = 1;
pub const MOUSE_MIDDLE: u32 = 2;

/// Public keyboard names and their raylib `KeyboardKey` values. Single
/// source of truth: `setup_api` registers each entry as `input.<name>`
/// on the Lua side using the raylib enum's i32 discriminant cast to
/// u32, and `InputState::sample` iterates this same table to fill the
/// per-frame bitmasks. Bit position = index into `KEY_TABLE`.
///
/// Only common keys are exposed; numpad, Insert/Home/End/PgUp/PgDn,
/// PrintScreen, etc. can be added on demand. Keep the length under 128
/// or widen the bitmask. `KEY_BACKTICK` is the friendlier alias for
/// raylib's `KEY_GRAVE` (the backtick/tilde key).
///
/// Note: this surface is the documented escape hatch for direct
/// keyboard reads (dev hotkeys, KB+M-only games). It deliberately
/// bypasses key remaps and gamepad bindings; games that want
/// remappable cross-device input should use the abstract `input.LEFT`
/// / `input.BTN1` actions.
pub const KEY_TABLE: &[(&str, KeyboardKey)] = &[
    // Letters
    ("KEY_A", KeyboardKey::KEY_A),
    ("KEY_B", KeyboardKey::KEY_B),
    ("KEY_C", KeyboardKey::KEY_C),
    ("KEY_D", KeyboardKey::KEY_D),
    ("KEY_E", KeyboardKey::KEY_E),
    ("KEY_F", KeyboardKey::KEY_F),
    ("KEY_G", KeyboardKey::KEY_G),
    ("KEY_H", KeyboardKey::KEY_H),
    ("KEY_I", KeyboardKey::KEY_I),
    ("KEY_J", KeyboardKey::KEY_J),
    ("KEY_K", KeyboardKey::KEY_K),
    ("KEY_L", KeyboardKey::KEY_L),
    ("KEY_M", KeyboardKey::KEY_M),
    ("KEY_N", KeyboardKey::KEY_N),
    ("KEY_O", KeyboardKey::KEY_O),
    ("KEY_P", KeyboardKey::KEY_P),
    ("KEY_Q", KeyboardKey::KEY_Q),
    ("KEY_R", KeyboardKey::KEY_R),
    ("KEY_S", KeyboardKey::KEY_S),
    ("KEY_T", KeyboardKey::KEY_T),
    ("KEY_U", KeyboardKey::KEY_U),
    ("KEY_V", KeyboardKey::KEY_V),
    ("KEY_W", KeyboardKey::KEY_W),
    ("KEY_X", KeyboardKey::KEY_X),
    ("KEY_Y", KeyboardKey::KEY_Y),
    ("KEY_Z", KeyboardKey::KEY_Z),
    // Digits (top row)
    ("KEY_0", KeyboardKey::KEY_ZERO),
    ("KEY_1", KeyboardKey::KEY_ONE),
    ("KEY_2", KeyboardKey::KEY_TWO),
    ("KEY_3", KeyboardKey::KEY_THREE),
    ("KEY_4", KeyboardKey::KEY_FOUR),
    ("KEY_5", KeyboardKey::KEY_FIVE),
    ("KEY_6", KeyboardKey::KEY_SIX),
    ("KEY_7", KeyboardKey::KEY_SEVEN),
    ("KEY_8", KeyboardKey::KEY_EIGHT),
    ("KEY_9", KeyboardKey::KEY_NINE),
    // Function row
    ("KEY_F1", KeyboardKey::KEY_F1),
    ("KEY_F2", KeyboardKey::KEY_F2),
    ("KEY_F3", KeyboardKey::KEY_F3),
    ("KEY_F4", KeyboardKey::KEY_F4),
    ("KEY_F5", KeyboardKey::KEY_F5),
    ("KEY_F6", KeyboardKey::KEY_F6),
    ("KEY_F7", KeyboardKey::KEY_F7),
    ("KEY_F8", KeyboardKey::KEY_F8),
    ("KEY_F9", KeyboardKey::KEY_F9),
    ("KEY_F10", KeyboardKey::KEY_F10),
    ("KEY_F11", KeyboardKey::KEY_F11),
    ("KEY_F12", KeyboardKey::KEY_F12),
    // Specials
    ("KEY_SPACE", KeyboardKey::KEY_SPACE),
    ("KEY_ENTER", KeyboardKey::KEY_ENTER),
    ("KEY_ESCAPE", KeyboardKey::KEY_ESCAPE),
    ("KEY_TAB", KeyboardKey::KEY_TAB),
    ("KEY_BACKSPACE", KeyboardKey::KEY_BACKSPACE),
    ("KEY_DELETE", KeyboardKey::KEY_DELETE),
    // Arrows (prefixed so they don't collide with abstract input.LEFT etc.)
    ("KEY_LEFT", KeyboardKey::KEY_LEFT),
    ("KEY_RIGHT", KeyboardKey::KEY_RIGHT),
    ("KEY_UP", KeyboardKey::KEY_UP),
    ("KEY_DOWN", KeyboardKey::KEY_DOWN),
    // Modifiers (short names: LSHIFT, not LEFT_SHIFT)
    ("KEY_LSHIFT", KeyboardKey::KEY_LEFT_SHIFT),
    ("KEY_RSHIFT", KeyboardKey::KEY_RIGHT_SHIFT),
    ("KEY_LCTRL", KeyboardKey::KEY_LEFT_CONTROL),
    ("KEY_RCTRL", KeyboardKey::KEY_RIGHT_CONTROL),
    ("KEY_LALT", KeyboardKey::KEY_LEFT_ALT),
    ("KEY_RALT", KeyboardKey::KEY_RIGHT_ALT),
    // Punctuation. KEY_BACKTICK aliases raylib's KEY_GRAVE; nobody
    // outside Unicode docs calls it grave.
    ("KEY_BACKTICK", KeyboardKey::KEY_GRAVE),
    ("KEY_MINUS", KeyboardKey::KEY_MINUS),
    ("KEY_EQUAL", KeyboardKey::KEY_EQUAL),
    ("KEY_LBRACKET", KeyboardKey::KEY_LEFT_BRACKET),
    ("KEY_RBRACKET", KeyboardKey::KEY_RIGHT_BRACKET),
    ("KEY_BACKSLASH", KeyboardKey::KEY_BACKSLASH),
    ("KEY_SEMICOLON", KeyboardKey::KEY_SEMICOLON),
    ("KEY_APOSTROPHE", KeyboardKey::KEY_APOSTROPHE),
    ("KEY_COMMA", KeyboardKey::KEY_COMMA),
    ("KEY_PERIOD", KeyboardKey::KEY_PERIOD),
    ("KEY_SLASH", KeyboardKey::KEY_SLASH),
];

/// Lookup the bit index for a given Lua-side key value (raylib enum's
/// i32 discriminant cast to u32). Returns `None` for any value that
/// isn't in `KEY_TABLE`, which keeps `input.key_*` calls with bogus
/// arguments cheap and false rather than panicking.
fn key_bit_index(value: u32) -> Option<usize> {
    KEY_TABLE
        .iter()
        .position(|(_, k)| (*k as i32 as u32) == value)
}

/// Deadzone for analog-stick direction checks. Values within +/- this
/// range count as centered.
pub const STICK_DEADZONE: f32 = 0.3;

/// Upper bound on gamepad slots to poll. Matches sola-raylib max. Any connected
/// pad (Steam Deck built-in, external pad over USB/Bluetooth, dongle) fires
/// every action, independent of slot index, so hot-swapping works. Which
/// **player** a pad belongs to is `crate::players`' business, not its slot's.
pub const MAX_GAMEPADS: i32 = 4;

/// The engine's own binding for a single action: the key, the gamepad
/// button, and the analog-axis directions that all count as "this action
/// is pressed".
pub struct Binding {
    pub key: KeyboardKey,
    /// Nintendo gamepads swap two of these; read [`engine_button`].
    pub button: GamepadButton,
    /// (axis, sign) pairs. Sign is -1 for "tilt negative" or +1 for "tilt
    /// positive"; either direction past the deadzone triggers the action.
    pub axes: &'static [(GamepadAxis, i8)],
}

/// How many actions there are: ids `1..=ACTION_COUNT`.
pub const ACTION_COUNT: usize = 13;

/// Indexed by action_id - 1. The engine's own input map, under what the
/// game and the player choose (`crate::bindings`).
/// Add a new row and a matching `ACTION_*` constant to introduce a new
/// action; `is_valid_action` and `controller::resolve` will
/// automatically include it. Each physical button and each default key
/// fires exactly one action, and each action has one default key (ADR
/// 0011). Start, Guide and the stick clicks fire none; the arrow keys
/// fire none either, they drive stick 2 on keyboard
/// (`controller::arrow_stick`).
pub const BINDINGS: [Binding; ACTION_COUNT] = [
    // LEFT
    Binding {
        key: KeyboardKey::KEY_A,
        button: GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_LEFT,
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_X, -1)],
    },
    // RIGHT
    Binding {
        key: KeyboardKey::KEY_D,
        button: GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_RIGHT,
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_X, 1)],
    },
    // UP
    Binding {
        key: KeyboardKey::KEY_W,
        button: GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_UP,
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_Y, -1)],
    },
    // DOWN
    Binding {
        key: KeyboardKey::KEY_S,
        button: GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_DOWN,
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_Y, 1)],
    },
    // BTN1: J; south face (Xbox A, PS Cross). East on Nintendo.
    button(
        KeyboardKey::KEY_J,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    ),
    // BTN2: K; east face (Xbox B, PS Circle). South on Nintendo.
    button(
        KeyboardKey::KEY_K,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
    ),
    // BTN3: L; north face (Xbox Y, PS Triangle, Switch X).
    button(
        KeyboardKey::KEY_L,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP,
    ),
    // BTN4: `;`; west face (Xbox X, PS Square, Switch Y).
    button(
        KeyboardKey::KEY_SEMICOLON,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
    ),
    // L1: U; left bumper (Xbox LB, PS L1, Switch L).
    button(
        KeyboardKey::KEY_U,
        GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1,
    ),
    // L2: 7; left trigger (Xbox LT, PS L2, Switch ZL), fires
    // from half pulled (`controller::TRIGGER_THRESHOLD`).
    button(
        KeyboardKey::KEY_SEVEN,
        GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2,
    ),
    // R1: O; right bumper (Xbox RB, PS R1, Switch R).
    button(
        KeyboardKey::KEY_O,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
    ),
    // R2: 9; right trigger (Xbox RT, PS R2, Switch ZR), fires
    // from half pulled (`controller::TRIGGER_THRESHOLD`).
    button(
        KeyboardKey::KEY_NINE,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
    ),
    // SELECT: Tab; Select (Xbox View, PS Share, Switch -).
    button(
        KeyboardKey::KEY_TAB,
        GamepadButton::GAMEPAD_BUTTON_MIDDLE_LEFT,
    ),
];

/// A binding with no analog-stick direction.
const fn button(key: KeyboardKey, button: GamepadButton) -> Binding {
    Binding {
        key,
        button,
        axes: &[],
    }
}

fn binding(action: u32) -> Option<&'static Binding> {
    BINDINGS.get(action.checked_sub(1)? as usize)
}

/// The engine's own gamepad button for `action` on the given family: the
/// one in [`BINDINGS`], except for BTN1 and BTN2 on Nintendo. Nintendo's
/// UX swaps which face button is "primary" (A is east, B is south), so
/// those two swap south and east to make BTN1=primary and BTN2=cancel
/// feel native. BTN3, BTN4 and the shoulders stay put.
pub fn engine_button(action: u32, family: GamepadFamily) -> Option<GamepadButton> {
    use GamepadFamily::Nintendo;
    match (action, family) {
        (ACTION_BTN1, Nintendo) => Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT),
        (ACTION_BTN2, Nintendo) => Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN),
        _ => binding(action).map(|b| b.button),
    }
}

/// The actions the pause menu can't do without: it confirms with the first
/// and goes back with the second.
pub const MENU_ACTIONS: [u32; 2] = [ACTION_BTN1, ACTION_BTN2];

/// Names for `ACTION_*`, indexed by `action - 1`: the Lua constant
/// names (`input.BTN1`, ...), registered from this table, and what the
/// pause menu's Input views call an action the game doesn't name.
pub const ACTION_NAMES: [&str; ACTION_COUNT] = [
    "LEFT", "RIGHT", "UP", "DOWN", "BTN1", "BTN2", "BTN3", "BTN4", "L1", "L2", "R1", "R2", "SELECT",
];

fn key_label(k: KeyboardKey) -> &'static str {
    crate::keymap::display_label(k).unwrap_or("?")
}

/// Face-button glyph family. Detected from the connected gamepad's
/// name; falls back to Xbox for unknown / generic / Steam Deck pads.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum GamepadFamily {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

impl GamepadFamily {
    /// Substring-matches the gamepad name from `GetGamepadName`. Names
    /// vary by OS and driver, so the matchers are intentionally loose.
    pub fn detect(name: &str) -> Self {
        let n = name.to_ascii_lowercase();
        if n.contains("playstation")
            || n.contains("dualshock")
            || n.contains("dualsense")
            || n.contains("sony")
            || n.starts_with("ps")
        {
            return GamepadFamily::PlayStation;
        }
        if n.contains("switch")
            || n.contains("nintendo")
            || n.contains("joy-con")
            || n.contains("pro controller")
        {
            return GamepadFamily::Nintendo;
        }
        GamepadFamily::Xbox
    }
}

/// Tracks per-slot gamepad names across frames so the session can log
/// connect / disconnect / hot-swap events exactly once. Connection
/// events include the raw name and the detected family, which is
/// what you want when a controller's face buttons feel wrong: the
/// name is the only knob `GamepadFamily::detect` reads. A gamepad with no
/// button mapping also gets a warning (`warn_if_unmapped`).
///
/// Cheap to call every frame: the inner state is `MAX_GAMEPADS`
/// `Option<String>`s and the comparison is a string equality test
/// per slot.
pub struct GamepadProbe {
    last_seen: [Option<String>; MAX_GAMEPADS as usize],
}

impl GamepadProbe {
    pub fn new() -> Self {
        Self {
            last_seen: std::array::from_fn(|_| None),
        }
    }

    /// Polls every slot and emits one log line per state change.
    pub fn poll(&mut self, rl: &RaylibHandle) {
        for pad in 0..MAX_GAMEPADS {
            let idx = pad as usize;
            let current: Option<String> = if rl.is_gamepad_available(pad) {
                rl.get_gamepad_name(pad)
            } else {
                None
            };
            match (self.last_seen[idx].as_deref(), current.as_deref()) {
                (None, Some(name)) => {
                    let family = GamepadFamily::detect(name);
                    crate::msg::info!("gamepad {pad} connected: '{name}' (family: {family:?})");
                    warn_if_unmapped(rl, pad, name);
                }
                (Some(prev), Some(name)) if prev != name => {
                    let family = GamepadFamily::detect(name);
                    crate::msg::info!("gamepad {pad} changed: '{name}' (family: {family:?})");
                    warn_if_unmapped(rl, pad, name);
                }
                (Some(prev), None) => {
                    crate::msg::info!("gamepad {pad} disconnected: '{prev}'");
                }
                _ => {}
            }
            self.last_seen[idx] = current;
        }
    }
}

/// Warns that a gamepad's buttons will do nothing because no mapping fits
/// it, with the GUID a new mapping needs.
#[cfg(desktop)]
fn warn_if_unmapped(rl: &RaylibHandle, pad: i32, name: &str) {
    if let Some(guid) = crate::gamepad_mappings::unmapped_guid(rl, pad) {
        crate::msg::warn!(
            "gamepad {pad} ('{name}') has no button mapping, so its buttons and sticks are ignored (GUID {guid})"
        );
    }
}

/// The web and Android read gamepads without GLFW's mappings.
#[cfg(not(desktop))]
fn warn_if_unmapped(_rl: &RaylibHandle, _pad: i32, _name: &str) {}

impl Default for GamepadProbe {
    fn default() -> Self {
        Self::new()
    }
}

/// raylib's trigger axes, left then right, as `input.trigger(1)` and
/// `input.trigger(2)` number them.
pub const TRIGGER_AXES: [GamepadAxis; 2] = [
    GamepadAxis::GAMEPAD_AXIS_LEFT_TRIGGER,
    GamepadAxis::GAMEPAD_AXIS_RIGHT_TRIGGER,
];

/// The digital buttons raylib reports for the triggers, left then right.
pub const TRIGGER_BUTTONS: [GamepadButton; 2] = [
    GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
];

/// Family-aware label for a gamepad button. Used by the input tester
/// and Pad Config so the same physical button renders as "A" on Xbox,
/// "Cross" on PlayStation, and "B" on Switch. Falls through to "?" for
/// buttons outside the labeled set (dpad, stick clicks, etc.).
pub fn button_label(b: GamepadButton, family: GamepadFamily) -> &'static str {
    use GamepadButton::*;
    use GamepadFamily::*;
    // Face buttons differ by family. South face is always at the
    // bottom of the diamond but its label is A on Xbox, Cross on
    // PlayStation, B on Switch (Nintendo mirrors A/B/X/Y vs Xbox).
    match (b, family) {
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, Xbox) => "A",
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, PlayStation) => "Cross",
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, Nintendo) => "B",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, Xbox) => "B",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, PlayStation) => "Circle",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, Nintendo) => "A",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, Xbox) => "Y",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, PlayStation) => "Triangle",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, Nintendo) => "X",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, Xbox) => "X",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, PlayStation) => "Square",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, Nintendo) => "Y",
        (GAMEPAD_BUTTON_LEFT_FACE_LEFT, _) => "Left",
        (GAMEPAD_BUTTON_LEFT_FACE_RIGHT, _) => "Right",
        (GAMEPAD_BUTTON_LEFT_FACE_UP, _) => "Up",
        (GAMEPAD_BUTTON_LEFT_FACE_DOWN, _) => "Down",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, Xbox) => "LB",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, PlayStation) => "L1",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, Nintendo) => "L",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, Xbox) => "RB",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, PlayStation) => "R1",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, Nintendo) => "R",
        // Analog triggers (the squeeze-pull buttons, vs the digital
        // bumpers above): LT/RT on Xbox, L2/R2 on PlayStation, ZL/ZR
        // on Switch.
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, Xbox) => "LT",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, PlayStation) => "L2",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, Nintendo) => "ZL",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Xbox) => "RT",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, PlayStation) => "R2",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Nintendo) => "ZR",
        // Select, left of the pad's centre: View on Xbox (Back on the
        // 360), Share on PlayStation (Create on the DualSense), Minus
        // on Switch.
        (GAMEPAD_BUTTON_MIDDLE_LEFT, Xbox) => "View",
        (GAMEPAD_BUTTON_MIDDLE_LEFT, PlayStation) => "Share",
        (GAMEPAD_BUTTON_MIDDLE_LEFT, Nintendo) => "-",
        _ => "?",
    }
}

fn axis_label(axis: GamepadAxis, sign: i8) -> &'static str {
    match (axis, sign.signum()) {
        (GamepadAxis::GAMEPAD_AXIS_LEFT_X, -1) => "Left",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_X, 1) => "Right",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_Y, -1) => "Up",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_Y, 1) => "Down",
        _ => "?",
    }
}

/// Each action's binding as a keyboard and a gamepad string, for the
/// pause menu's Input Test table.
pub fn binding_columns(
    bindings: &Bindings,
    family: GamepadFamily,
) -> [(String, String); ACTION_COUNT] {
    std::array::from_fn(|i| {
        let action = (i + 1) as u32;
        let button = bindings.button(action, family);
        let mut gamepad: Vec<&'static str> = Vec::new();
        gamepad.extend(button.map(|b| button_label(b, family)));
        // A direction moved to another button shows that button alone,
        // though the stick still fires it. The d-pad and the stick label
        // the same ("Left", "Up", ...), so the column reads "Left"
        // instead of "Left, Left".
        if button.is_none() || button == engine_button(action, family) {
            for (axis, sign) in BINDINGS[i].axes {
                let label = axis_label(*axis, *sign);
                if !gamepad.contains(&label) {
                    gamepad.push(label);
                }
            }
        }
        let key = bindings.key(action).map_or("", key_label);
        (key.to_string(), gamepad.join(", "))
    })
}

/// Which input source most recently fired any bound action. Drives
/// `mapping_for` so games can render the right glyph based on what
/// the player just used. Stored on `InputState` and refreshed each
/// frame in `sample`.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    #[default]
    Keyboard,
    Gamepad,
}

impl InputSource {
    /// Lowercase name exposed to Lua as `input.last_source()` and the
    /// `input.SOURCE_*` constants.
    pub fn as_str(self) -> &'static str {
        match self {
            InputSource::Keyboard => "keyboard",
            InputSource::Gamepad => "gamepad",
        }
    }
}

/// Label of the primary binding for `action` on the given input source.
/// Returns `None` for unknown actions or when nothing on that source
/// fires the action (e.g. its key now belongs to another action).
pub fn mapping_for(
    action: u32,
    bindings: &Bindings,
    source: InputSource,
    family: GamepadFamily,
) -> Option<&'static str> {
    match source {
        InputSource::Keyboard => bindings.key(action).map(key_label),
        InputSource::Gamepad => match bindings.button(action, family) {
            Some(btn) => Some(button_label(btn, family)),
            None => {
                let (axis, sign) = binding(action)?.axes.first()?;
                Some(axis_label(*axis, *sign))
            }
        },
    }
}

/// `mapping_for` for every action, indexed by `action - 1`.
pub(crate) fn mapping_table(
    bindings: &Bindings,
    source: InputSource,
    family: GamepadFamily,
) -> [Option<&'static str>; ACTION_COUNT] {
    std::array::from_fn(|i| mapping_for((i + 1) as u32, bindings, source, family))
}

/// Gamepad slots to poll this frame. Empty while the window is
/// unfocused, so a controller used in another app can't drive the game
/// (raylib keeps reading pads regardless of focus); every slot again
/// once the window regains focus.
pub fn polled_gamepad_slots(window_focused: bool) -> std::ops::Range<i32> {
    if window_focused {
        0..MAX_GAMEPADS
    } else {
        0..0
    }
}

/// True if `action` is one of the exposed `ACTION_*` constants. Currently
/// only consumed by tests, but kept public for future runtime validation.
#[allow(dead_code)]
pub fn is_valid_action(action: u32) -> bool {
    binding(action).is_some()
}

/// Inverts the screen-to-game render transform so a window-pixel mouse
/// position becomes game-pixel coords. Pure (no raylib handle), so tests
/// can exercise the math directly. May return values outside
/// `0..game.w` / `0..game.h` when the cursor is over the letterbox
/// bars; games can detect that with a simple bounds check.
pub fn screen_to_game(
    mouse_x: f32,
    mouse_y: f32,
    screen_w: i32,
    screen_h: i32,
    res: crate::config::Resolution,
    pixel_perfect: bool,
) -> (i32, i32) {
    let (scale, ox, oy) =
        crate::render::game_view_transform(screen_w, screen_h, res, pixel_perfect);
    let gx = ((mouse_x - ox) / scale).floor() as i32;
    let gy = ((mouse_y - oy) / scale).floor() as i32;
    (gx, gy)
}

/// True when game-space point `(px, py)` lies in the rectangle at
/// `(x, y)` sized `w` x `h`. Left/top edges are inside, right/bottom
/// edges (`x + w`, `y + h`) are outside, so a `w` x `h` rect covers
/// exactly `w * h` game pixels.
pub fn point_in_rect(px: i32, py: i32, x: f32, y: f32, w: f32, h: f32) -> bool {
    let (px, py) = (px as f32, py as f32);
    px >= x && py >= y && px < x + w && py < y + h
}

fn mouse_button_from_u32(button: u32) -> Option<MouseButton> {
    match button {
        MOUSE_LEFT => Some(MouseButton::MOUSE_BUTTON_LEFT),
        MOUSE_RIGHT => Some(MouseButton::MOUSE_BUTTON_RIGHT),
        MOUSE_MIDDLE => Some(MouseButton::MOUSE_BUTTON_MIDDLE),
        _ => None,
    }
}

/// Toggles the OS cursor's visibility. Called by the session at frame
/// start when a Lua-side `input.set_mouse_visible` is pending; the
/// closure itself just records the request into a `Cell` so it can be
/// applied here, where `&mut RaylibHandle` is freely available outside
/// of any `begin_texture_mode` borrow.
pub fn set_mouse_visible(rl: &mut RaylibHandle, visible: bool) {
    if visible {
        rl.show_cursor();
    } else {
        rl.hide_cursor();
    }
}

/// This frame's raw touch points, read once per frame. On the web they
/// come from the browser's touch events (`web/neko_touch.js`), every
/// active touch included; [`crate::touch::FingerTracker`] applies the
/// [`MAX_TOUCHES`] cap. Elsewhere they come from raylib: the Android
/// touch screen, or GLFW on desktop, which reports none.
pub struct RawTouches {
    points: Vec<RawTouch>,
}

/// One browser touch as `web/neko_touch.js` keeps it: its
/// `Touch.identifier` and its position as a fraction of the canvas's CSS
/// box (0..1 inside it).
#[cfg(any(test, web))]
#[derive(Copy, Clone, Debug)]
pub struct CanvasTouch {
    pub id: i32,
    pub x: f64,
    pub y: f64,
}

#[cfg(web)]
unsafe extern "C" {
    // Defined by `web/neko_touch.js` and linked via `--js-library`:
    // the browser's active touches on the canvas, indexed 0..count.
    fn neko_touch_count() -> i32;
    fn neko_touch_id(i: i32) -> i32;
    fn neko_touch_x(i: i32) -> f64;
    fn neko_touch_y(i: i32) -> f64;
    // 1 when the browser's main pointer is a finger, else 0.
    fn neko_touch_is_main_pointer() -> i32;
}

/// Whether the player's main pointer is a finger, as on a phone or tablet:
/// always on Android, what the browser says on the web, never on desktop.
/// A laptop with a touch screen counts as a mouse.
pub fn main_pointer_is_finger() -> bool {
    #[cfg(web)]
    {
        // SAFETY: a call into the JS library that takes nothing and
        // returns a plain value.
        unsafe { neko_touch_is_main_pointer() != 0 }
    }
    #[cfg(not(web))]
    {
        cfg!(android)
    }
}

impl RawTouches {
    /// Reads every active browser touch. Reading from the browser rather
    /// than raylib matters past 8 fingers: raylib stores only the first 8
    /// touches of each event, so a finger waiting beyond them stays out of
    /// its list until another touch event arrives.
    #[cfg(web)]
    pub fn read(rl: &RaylibHandle) -> Self {
        // SAFETY: plain value calls into the JS library; indices stay
        // below the count read in the same synchronous frame.
        let canvas: Vec<CanvasTouch> = unsafe {
            (0..neko_touch_count())
                .map(|i| CanvasTouch {
                    id: neko_touch_id(i),
                    x: neko_touch_x(i),
                    y: neko_touch_y(i),
                })
                .collect()
        };
        Self::from_canvas(&canvas, rl.get_screen_width(), rl.get_screen_height())
    }

    #[cfg(not(web))]
    pub fn read(rl: &RaylibHandle) -> Self {
        let len = (rl.get_touch_point_count() as usize).min(MAX_TOUCHES);
        let points = (0..len as u32)
            .map(|i| {
                let pos = rl.get_touch_position(i);
                RawTouch {
                    id: rl.get_touch_point_id(i),
                    x: pos.x,
                    y: pos.y,
                }
            })
            .collect();
        Self { points }
    }

    /// Scales canvas-fraction touches to window pixels: the space raylib's
    /// `GetTouchPosition` reports (canvas CSS pixels × screen size / canvas
    /// CSS size), which the mouse letterbox inversion expects.
    #[cfg(any(test, web))]
    pub fn from_canvas(touches: &[CanvasTouch], screen_w: i32, screen_h: i32) -> Self {
        let points = touches
            .iter()
            .map(|t| RawTouch {
                id: t.id,
                x: (t.x * screen_w as f64) as f32,
                y: (t.y * screen_h as f64) as f32,
            })
            .collect();
        Self { points }
    }

    pub fn as_slice(&self) -> &[RawTouch] {
        &self.points
    }
}

/// Render-side knobs `InputState::sample` needs to translate the OS
/// mouse position into game-pixel coords. Lives outside the function
/// signature so adding a new render-dependent field doesn't bloat
/// every caller.
#[derive(Copy, Clone)]
pub struct SampleConfig {
    pub res: crate::config::Resolution,
    pub pixel_perfect: bool,
}

/// State-side context for `InputState::sample`: this frame's keys and
/// pads as sampled once from raylib, what fires each action, last
/// frame's analog history, and the previous frame's source/pad so glyphs
/// stay stable across idle frames.
#[derive(Copy, Clone)]
pub struct SampleContext<'a> {
    pub controls: &'a ControllerFrame,
    pub bindings: &'a Bindings,
    pub history: &'a controller::AnalogHistory,
    pub prior_source: InputSource,
    pub prior_pad: Option<i32>,
}

/// One frame's worth of input state, sampled from raylib. `Copy` so the
/// session can stash the latest snapshot in a `Cell<InputState>` and
/// the Lua closures can read whole snapshots cheaply on each call. The
/// action fields are bitmasks indexed by `action - 1`.
#[derive(Default, Copy, Clone)]
pub struct InputState {
    actions_down: u32,
    actions_pressed: u32,
    actions_released: u32,
    /// Bitmasks indexed by position in `KEY_TABLE`. u128 is enough for
    /// 75-ish keys; widen if `KEY_TABLE` ever grows past 128 entries.
    keys_held: u128,
    keys_pressed: u128,
    keys_released: u128,
    mouse_left_down: bool,
    mouse_right_down: bool,
    mouse_middle_down: bool,
    mouse_left_pressed: bool,
    mouse_right_pressed: bool,
    mouse_middle_pressed: bool,
    mouse_left_released: bool,
    mouse_right_released: bool,
    mouse_middle_released: bool,
    mouse_x: i32,
    mouse_y: i32,
    /// How far the mouse moved this frame, in game pixels. Measured by the
    /// **mouse grab**, `0, 0` until the session stores it.
    mouse_delta: (f32, f32),
    /// True when the OS cursor is inside the window. Outside it raylib
    /// keeps reporting the last in-window position, so `mouse_over`
    /// checks this first.
    cursor_on_screen: bool,
    /// Per-frame vertical scroll delta. Positive when scrolled up this
    /// frame, negative when down, 0 when no scroll. Floats supported
    /// (trackpads emit fractional per-frame values).
    mouse_scroll: f32,
    /// Per-action label for the currently-active source's primary
    /// binding. Indexed by `action - 1`. Pre-computed in `sample` so
    /// the `input.mapping_for` Lua closure stays cheap.
    mapping: [Option<&'static str>; ACTION_COUNT],
    last_source: InputSource,
    /// Slot of the most recently active gamepad, carried forward across
    /// frames so glyphs stay stable when no input fires. `None` until
    /// any gamepad has fired this session. Drives `gamepad_family` for
    /// the precomputed `mapping` so multi-pad setups label correctly.
    last_pad: Option<i32>,
    gamepad_family: GamepadFamily,
    /// Sticks and triggers from `controller::resolve_analog`, with the
    /// touch overlay's fallback applied. Read by `input.stick(n)` and
    /// `input.trigger(n)`.
    analog: controller::Analog,
    /// Touch points by index, positions in game pixels. Filled by
    /// `set_touches` after `sample`.
    touches: TouchFrame<(i32, i32)>,
}

impl InputState {
    /// Rolls this frame's keys and pads (`ctx.controls`, sampled once
    /// by the session) and raylib's mouse into a snapshot. Called at the
    /// top of each frame, before user Lua runs. `prior_source` and
    /// `prior_pad` carry forward when no bound input fired this frame,
    /// so glyphs stay stable across idle moments.
    pub fn sample(rl: &RaylibHandle, cfg: SampleConfig, ctx: SampleContext<'_>) -> Self {
        let SampleConfig { res, pixel_perfect } = cfg;
        let SampleContext {
            controls,
            bindings,
            history,
            prior_source,
            prior_pad,
        } = ctx;
        let actions = controller::resolve(controls, bindings, history);
        let m = rl.get_mouse_position();
        let sw = rl.get_screen_width();
        let sh = rl.get_screen_height();
        let (mx, my) = screen_to_game(m.x, m.y, sw, sh, res, pixel_perfect);
        let (last_source, fired_pad) =
            controller::detect_source(controls, bindings, history, prior_source);
        // Carry the slot forward when nothing fired so a stretch of
        // idle frames doesn't wipe the glyph identity.
        let last_pad = fired_pad.or(prior_pad);
        // Family follows whichever pad was last actively used. Falls
        // back to the active family before any pad has fired so glyphs
        // render reasonably on first frame.
        let gamepad_family = match last_pad {
            Some(pad) => controls.pad_family(pad),
            None => controls.active_family(),
        };
        let analog = controller::resolve_analog(
            controls,
            bindings,
            history,
            last_source,
            last_pad,
            actions.actions_down,
        );
        let mapping = mapping_table(bindings, last_source, gamepad_family);
        let mut keys_held = 0u128;
        let mut keys_pressed = 0u128;
        let mut keys_released = 0u128;
        for (i, (_, key)) in KEY_TABLE.iter().enumerate() {
            let bit = 1u128 << i;
            if controls.keys_down.contains(*key) {
                keys_held |= bit;
            }
            if controls.keys_pressed.contains(*key) {
                keys_pressed |= bit;
            }
            if controls.keys_released.contains(*key) {
                keys_released |= bit;
            }
        }
        Self {
            actions_down: actions.actions_down,
            actions_pressed: actions.actions_pressed,
            actions_released: actions.actions_released,
            keys_held,
            keys_pressed,
            keys_released,
            mouse_left_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_left_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_left_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_x: mx,
            mouse_y: my,
            mouse_delta: (0.0, 0.0),
            cursor_on_screen: rl.is_cursor_on_screen(),
            mouse_scroll: rl.get_mouse_wheel_move(),
            mapping,
            last_source,
            last_pad,
            gamepad_family,
            analog,
            touches: [None; MAX_TOUCHES],
        }
    }

    /// Stores this frame's tracked touch points, converting each from
    /// window pixels to game pixels with the mouse's letterbox inversion.
    pub fn set_touches(
        &mut self,
        frame: &TouchFrame,
        screen_w: i32,
        screen_h: i32,
        cfg: SampleConfig,
    ) {
        self.touches = frame.map(|p| {
            p.map(|p| TouchPoint {
                held: p.held,
                pressed: p.pressed,
                released: p.released,
                pos: screen_to_game(
                    p.pos.0,
                    p.pos.1,
                    screen_w,
                    screen_h,
                    cfg.res,
                    cfg.pixel_perfect,
                ),
            })
        });
    }

    /// Folds the **touch overlay**'s presses into this snapshot: its
    /// action bits join the key and pad bits, a touch stick (while a
    /// finger holds it) is stick 1 or 2, the fingers it owns
    /// disappear from `input.touch*`, and when it owns the finger behind
    /// the web's synthesised mouse the left button reads as untouched.
    pub fn apply_overlay(&mut self, presses: &OverlayPresses) {
        self.actions_down |= presses.held;
        self.actions_pressed |= presses.pressed;
        self.actions_released |= presses.released;
        // `last_source` doesn't change here, so on keyboard stick 2
        // already holds the arrows from `sample`; keep them.
        if let Some(fallback) =
            controller::action_analog(self.last_source, self.actions_down, self.analog.sticks[1])
        {
            self.analog = fallback;
        }
        // A finger on a touch stick wins whatever the source: the player
        // is touching it right now.
        self.analog = self.analog.with_touch_sticks(presses.sticks);
        self.clear_touches(presses.owned);
        if presses.owns_mouse {
            self.mouse_left_down = false;
            self.mouse_left_pressed = false;
            self.mouse_left_released = false;
        }
    }

    /// Touch point at 1-based Lua index `i`. Anything that isn't a whole
    /// number in `1..=MAX_TOUCHES` reads as no touch.
    fn touch_point(&self, i: f64) -> Option<TouchPoint<(i32, i32)>> {
        if i.fract() != 0.0 || !(1.0..=MAX_TOUCHES as f64).contains(&i) {
            return None;
        }
        self.touches[i as usize - 1]
    }

    /// Bitmask of touch indices (bit `i` = index `i + 1`) whose point
    /// satisfies `pred`.
    fn touch_bits(&self, pred: impl Fn(&TouchPoint<(i32, i32)>) -> bool) -> u8 {
        self.touches
            .iter()
            .enumerate()
            .filter(|(_, p)| p.as_ref().is_some_and(&pred))
            .fold(0, |bits, (i, _)| bits | 1 << i)
    }

    /// Hides the touch points whose bit is set in `mask` (bit `i` =
    /// index `i + 1`), as if no finger had those indices.
    fn clear_touches(&mut self, mask: u8) {
        for (i, p) in self.touches.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                *p = None;
            }
        }
    }

    /// Game-space position of touch point `i`, including on its release
    /// frame; `None` when no finger has that index.
    pub fn touch(&self, i: f64) -> Option<(i32, i32)> {
        self.touch_point(i).map(|p| p.pos)
    }

    pub fn touch_held(&self, i: f64) -> bool {
        self.touch_point(i).is_some_and(|p| p.held)
    }

    pub fn touch_pressed(&self, i: f64) -> bool {
        self.touch_point(i).is_some_and(|p| p.pressed)
    }

    pub fn touch_released(&self, i: f64) -> bool {
        self.touch_point(i).is_some_and(|p| p.released)
    }

    pub fn mapping_for(&self, action: u32) -> Option<&'static str> {
        let i = action.checked_sub(1)? as usize;
        self.mapping.get(i).copied().flatten()
    }

    pub fn last_source(&self) -> InputSource {
        self.last_source
    }

    pub fn last_pad(&self) -> Option<i32> {
        self.last_pad
    }

    pub fn gamepad_family(&self) -> GamepadFamily {
        self.gamepad_family
    }

    pub fn action_down(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_down & (1 << i) != 0)
            .unwrap_or(false)
    }

    pub fn action_pressed(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_pressed & (1 << i) != 0)
            .unwrap_or(false)
    }

    pub fn action_released(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_released & (1 << i) != 0)
            .unwrap_or(false)
    }

    pub fn mouse_button_down(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_down,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_down,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_down,
            _ => false,
        }
    }

    pub fn mouse_button_pressed(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_pressed,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_pressed,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_pressed,
            _ => false,
        }
    }

    pub fn mouse_button_released(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_released,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_released,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_released,
            _ => false,
        }
    }

    pub fn key_held(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_held & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn key_pressed(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_pressed & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn key_released(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_released & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn mouse_position(&self) -> (i32, i32) {
        (self.mouse_x, self.mouse_y)
    }

    /// True when the cursor is inside the window and over the game-space
    /// rectangle at `(x, y)` sized `w` x `h`. See [`point_in_rect`] for
    /// the edge rules.
    pub fn mouse_over(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.cursor_on_screen && point_in_rect(self.mouse_x, self.mouse_y, x, y, w, h)
    }

    /// Stick `n` (1 = left, 2 = right) as `x, y` in `-1..1`, or `None`
    /// for any other `n`.
    pub fn stick(&self, n: f64) -> Option<controller::Stick> {
        self.analog.stick(n)
    }

    /// Trigger `n` (1 = left, 2 = right) in `0..1`, or `None` for any
    /// other `n`.
    pub fn trigger(&self, n: f64) -> Option<f32> {
        self.analog.trigger(n)
    }

    /// Test-only snapshot with both triggers set.
    #[cfg(test)]
    pub fn with_triggers_for_test(triggers: [f32; 2]) -> Self {
        Self {
            analog: controller::Analog {
                triggers,
                ..controller::Analog::default()
            },
            ..Self::default()
        }
    }

    /// Test-only snapshot with both sticks set.
    #[cfg(test)]
    pub fn with_sticks_for_test(sticks: [controller::Stick; 2]) -> Self {
        Self {
            analog: controller::Analog {
                sticks,
                ..controller::Analog::default()
            },
            ..Self::default()
        }
    }

    /// A snapshot with nothing held, labelled for the keyboard from
    /// `bindings`: what a game sees with no player, under `nekomata check`.
    #[cfg(desktop)]
    pub fn idle(bindings: &Bindings) -> Self {
        let source = InputSource::Keyboard;
        let family = GamepadFamily::default();
        Self {
            mapping: mapping_table(bindings, source, family),
            last_source: source,
            gamepad_family: family,
            ..Self::default()
        }
    }

    /// Test-only snapshot with these action bitmasks (bit `i` = action
    /// `i + 1`) and `mapping_for` labels for `source` / `family` under
    /// the engine's own bindings.
    #[cfg(test)]
    pub fn for_test(
        down: u32,
        pressed: u32,
        released: u32,
        source: InputSource,
        family: GamepadFamily,
    ) -> Self {
        Self {
            actions_down: down,
            actions_pressed: pressed,
            actions_released: released,
            mapping: mapping_table(&Bindings::default(), source, family),
            last_source: source,
            gamepad_family: family,
            ..Self::default()
        }
    }

    /// Puts the mouse at game-space `(x, y)`, where the **mouse grab**
    /// holds it: raylib's own position means nothing meanwhile.
    pub fn hold_mouse_at(&mut self, (x, y): (i32, i32)) {
        self.mouse_x = x;
        self.mouse_y = y;
        self.cursor_on_screen = true;
    }

    /// Stores how far the mouse moved this frame, in game pixels.
    pub fn set_mouse_delta(&mut self, delta: (f32, f32)) {
        self.mouse_delta = delta;
    }

    /// How far the mouse moved this frame, in game pixels, fractions kept.
    pub fn mouse_delta(&self) -> (f32, f32) {
        self.mouse_delta
    }

    /// Test-only snapshot with the mouse at game-space `(x, y)`.
    #[cfg(test)]
    pub fn with_mouse_for_test(x: i32, y: i32, cursor_on_screen: bool) -> Self {
        Self {
            mouse_x: x,
            mouse_y: y,
            cursor_on_screen,
            ..Self::default()
        }
    }

    /// Test-only: this snapshot with the left mouse button down, and
    /// whether it went down or up this frame.
    #[cfg(test)]
    pub fn with_left_button_for_test(self, down: bool, pressed: bool, released: bool) -> Self {
        Self {
            mouse_left_down: down,
            mouse_left_pressed: pressed,
            mouse_left_released: released,
            ..self
        }
    }

    /// Per-frame vertical scroll delta. Positive when scrolled up this
    /// frame, negative when down, 0 when no scroll. Match against `> 0`
    /// / `< 0` rather than equality with `1` / `-1` since trackpads can
    /// emit fractional values.
    pub fn mouse_scroll(&self) -> f32 {
        self.mouse_scroll
    }
}

/// Suppresses inputs that the player was holding while the pause menu
/// was open or as it closed, so the BTN1/BTN2 press that exits the
/// menu (or any input held during it) doesn't leak into `_update`
/// once the game resumes. Each suppressed input stays masked through
/// its release frame and clears after, so a quick re-press registers
/// normally.
#[derive(Default, Copy, Clone)]
pub struct InputSwallow {
    actions: u32,
    keys: u128,
    mouse_left: bool,
    mouse_right: bool,
    mouse_middle: bool,
    /// Touch point indices (bit `i` = index `i + 1`) masked until their
    /// finger lifts.
    touches: u8,
}

impl InputSwallow {
    pub fn new() -> Self {
        Self::default()
    }

    /// Refreshes the mask from the just-sampled state. `capture=true`
    /// (pause is open or just closed) replaces the mask with the
    /// current down set; `capture=false` drains, keeping only bits
    /// whose source is still down or lifting this frame, so the release
    /// edge stays hidden too. A bit drops on the frame after its lift,
    /// or as soon as it's pressed afresh.
    pub fn update(&mut self, sampled: &InputState, capture: bool) {
        let s = sampled;
        if capture {
            self.actions = s.actions_down;
            self.keys = s.keys_held;
            self.mouse_left = s.mouse_left_down;
            self.mouse_right = s.mouse_right_down;
            self.mouse_middle = s.mouse_middle_down;
            // Every finger on the screen, including one lifting right
            // now, so its release edge stays hidden too.
            self.touches = s.touch_bits(|p| p.held || p.released);
        } else {
            self.actions &= (s.actions_down | s.actions_released) & !s.actions_pressed;
            self.keys &= (s.keys_held | s.keys_released) & !s.keys_pressed;
            self.mouse_left &= still_there(
                s.mouse_left_down,
                s.mouse_left_pressed,
                s.mouse_left_released,
            );
            self.mouse_right &= still_there(
                s.mouse_right_down,
                s.mouse_right_pressed,
                s.mouse_right_released,
            );
            self.mouse_middle &= still_there(
                s.mouse_middle_down,
                s.mouse_middle_pressed,
                s.mouse_middle_released,
            );
            // Same rule per finger. A pressed index is a new finger that
            // took the freed index, so it drops out of the mask.
            self.touches &= s.touch_bits(|p| still_there(p.held, p.pressed, p.released));
        }
    }

    /// Zeros the masked actions/keys/buttons in `state` so user Lua
    /// doesn't see them. Released bits are masked too: the game never
    /// saw the corresponding press, so it shouldn't see the release.
    pub fn apply(&self, state: &mut InputState) {
        let inv_actions = !self.actions;
        state.actions_down &= inv_actions;
        state.actions_pressed &= inv_actions;
        state.actions_released &= inv_actions;
        let inv_keys = !self.keys;
        state.keys_held &= inv_keys;
        state.keys_pressed &= inv_keys;
        state.keys_released &= inv_keys;
        if self.mouse_left {
            state.mouse_left_down = false;
            state.mouse_left_pressed = false;
            state.mouse_left_released = false;
        }
        if self.mouse_right {
            state.mouse_right_down = false;
            state.mouse_right_pressed = false;
            state.mouse_right_released = false;
        }
        if self.mouse_middle {
            state.mouse_middle_down = false;
            state.mouse_middle_pressed = false;
            state.mouse_middle_released = false;
        }
        state.clear_touches(self.touches);
    }
}

/// True while a swallowed input is the same press it was at capture:
/// still down, or lifting this frame, and not freshly pressed.
fn still_there(down: bool, pressed: bool, released: bool) -> bool {
    (down || released) && !pressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Keymap;
    use crate::pad_map::PadMap;

    #[test]
    fn all_known_actions_are_valid() {
        for a in [
            ACTION_LEFT,
            ACTION_RIGHT,
            ACTION_UP,
            ACTION_DOWN,
            ACTION_BTN1,
            ACTION_BTN2,
            ACTION_BTN3,
            ACTION_BTN4,
            ACTION_L1,
            ACTION_L2,
            ACTION_R1,
            ACTION_R2,
            ACTION_SELECT,
        ] {
            assert!(is_valid_action(a), "action {a} should be valid");
        }
    }

    #[test]
    fn unknown_actions_are_not_valid() {
        assert!(!is_valid_action(0));
        assert!(!is_valid_action(14));
        assert!(!is_valid_action(99));
        assert!(!is_valid_action(u32::MAX));
    }

    #[test]
    fn binding_columns_cover_every_action_with_filled_keyboard_and_gamepad() {
        let keymap = Keymap::default();
        let pad_map = PadMap::default();
        let cols = binding_columns(&Bindings::remapped(&keymap, &pad_map), GamepadFamily::Xbox);
        assert_eq!(cols.len(), BINDINGS.len());
        for (i, (kb, gp)) in cols.iter().enumerate() {
            let name = ACTION_NAMES[i];
            assert!(
                !kb.is_empty(),
                "action {name} (#{n}) keyboard column was empty",
                name = name,
                n = i + 1
            );
            assert!(
                !kb.contains("?"),
                "action {name} keyboard column has unknown source: {kb:?}",
                name = name,
                kb = kb
            );
            assert!(
                !gp.is_empty(),
                "action {name} (#{n}) gamepad column was empty",
                name = name,
                n = i + 1
            );
        }
    }

    #[test]
    fn binding_columns_swaps_keyboard_portion_for_override() {
        let mut keymap = Keymap::default();
        keymap.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
        let pad_map = PadMap::default();
        let cols = binding_columns(&Bindings::remapped(&keymap, &pad_map), GamepadFamily::Xbox);
        let (kb, gp) = &cols[ACTION_LEFT as usize - 1];
        assert_eq!(kb, "W");
        assert!(!gp.contains('W'));
        assert!(
            gp.contains("Left"),
            "gamepad column must survive keyboard override: {gp}"
        );
    }

    #[test]
    fn mapping_for_keyboard_returns_override_or_first_default() {
        let mut keymap = Keymap::default();
        let pad_map = PadMap::default();
        let xbox = GamepadFamily::Xbox;
        assert_eq!(
            mapping_for(
                ACTION_LEFT,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("A"),
        );
        keymap.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
        assert_eq!(
            mapping_for(
                ACTION_LEFT,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("W"),
        );
        // Unknown action.
        assert_eq!(
            mapping_for(
                99,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            None,
        );
    }

    #[test]
    fn mapping_for_keyboard_shows_punctuation_as_its_glyph() {
        let mut keymap = Keymap::default();
        let pad_map = PadMap::default();
        let xbox = GamepadFamily::Xbox;
        let label = |keymap: &Keymap, action| {
            mapping_for(
                action,
                &Bindings::remapped(keymap, &pad_map),
                InputSource::Keyboard,
                xbox,
            )
        };
        assert_eq!(label(&keymap, ACTION_BTN4), Some(";"));
        keymap.overrides[ACTION_BTN1 as usize - 1] = Some(KeyboardKey::KEY_COMMA);
        keymap.overrides[ACTION_BTN2 as usize - 1] = Some(KeyboardKey::KEY_SLASH);
        assert_eq!(label(&keymap, ACTION_BTN1), Some(","));
        assert_eq!(label(&keymap, ACTION_BTN2), Some("/"));
    }

    #[test]
    fn mapping_for_keyboard_labels_arbitrary_remapped_keys() {
        // Any key the pause menu accepts as an override must produce a
        // real label, not "?". Regression: input::key_label used to
        // duplicate a tiny subset of keymap::key_label and fell through
        // to "?" for letters like U, I, O.
        let mut keymap = Keymap::default();
        let pad_map = PadMap::default();
        let xbox = GamepadFamily::Xbox;
        keymap.overrides[ACTION_BTN1 as usize - 1] = Some(KeyboardKey::KEY_U);
        keymap.overrides[ACTION_BTN2 as usize - 1] = Some(KeyboardKey::KEY_I);
        keymap.overrides[ACTION_BTN3 as usize - 1] = Some(KeyboardKey::KEY_O);
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("U"),
        );
        assert_eq!(
            mapping_for(
                ACTION_BTN2,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("I"),
        );
        assert_eq!(
            mapping_for(
                ACTION_BTN3,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("O"),
        );
    }

    #[test]
    fn mapping_for_keyboard_skips_defaults_used_as_overrides_elsewhere() {
        // RIGHT remapped to A. LEFT's only default key has been
        // claimed, so it has no keyboard label.
        let mut keymap = Keymap::default();
        let pad_map = PadMap::default();
        let xbox = GamepadFamily::Xbox;
        keymap.overrides[ACTION_RIGHT as usize - 1] = Some(KeyboardKey::KEY_A);
        assert_eq!(
            mapping_for(
                ACTION_LEFT,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            None,
        );
        assert_eq!(
            mapping_for(
                ACTION_RIGHT,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Keyboard,
                xbox
            ),
            Some("A"),
        );
    }

    #[test]
    fn mapping_for_gamepad_returns_first_button_or_axis_per_family() {
        let keymap = Keymap::default();
        let pad_map = PadMap::default();
        // Xbox: BTN1 south face = "A".
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Xbox
            ),
            Some("A"),
        );
        // PlayStation: south face = "Cross".
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::PlayStation,
            ),
            Some("Cross"),
        );
        // Directional actions have no buttons in BINDINGS; they fall
        // through to the first dpad entry, family-agnostic.
        assert_eq!(
            mapping_for(
                ACTION_LEFT,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::PlayStation
            ),
            Some("Left"),
        );
    }

    #[test]
    fn nintendo_swaps_btn1_and_btn2_face_buttons() {
        // Switch convention: A (east) = primary, B (south) = cancel.
        // Nekomata swaps so BTN1 fires from A and BTN2 from B, matching
        // every native Switch game.
        let keymap = Keymap::default();
        let pad_map = PadMap::default();
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Nintendo,
            ),
            Some("A"),
        );
        assert_eq!(
            mapping_for(
                ACTION_BTN2,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Nintendo,
            ),
            Some("B"),
        );
        // BTN3 is unaffected (north + west buttons read the same on
        // any family).
        assert_eq!(
            mapping_for(
                ACTION_BTN3,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Nintendo,
            ),
            Some("X"),
        );
    }

    #[test]
    fn pad_map_override_replaces_gamepad_label_and_disables_nintendo_swap() {
        // Pico-8-style replace: when BTN1 is bound to R1, that's what
        // the glyph reports, even on a Switch pad, where the south/east
        // swap would otherwise reassign BTN1 to face-right.
        let keymap = Keymap::default();
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_BTN1 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1);
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Xbox,
            ),
            Some("RB"),
        );
        assert_eq!(
            mapping_for(
                ACTION_BTN1,
                &Bindings::remapped(&keymap, &pad_map),
                InputSource::Gamepad,
                GamepadFamily::Nintendo,
            ),
            Some("R"),
        );
    }

    #[test]
    fn pad_map_override_suppresses_default_when_used_elsewhere() {
        // BTN1 remapped to face-right (Xbox B / Nintendo A). BTN2's
        // only default is face-right; that default must be suppressed
        // so the button only fires its current owner.
        let keymap = Keymap::default();
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_BTN1 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
        let cols = binding_columns(&Bindings::remapped(&keymap, &pad_map), GamepadFamily::Xbox);
        let (_, btn1_gp) = &cols[ACTION_BTN1 as usize - 1];
        let (_, btn2_gp) = &cols[ACTION_BTN2 as usize - 1];
        assert_eq!(btn1_gp, "B", "BTN1 column shows its single override");
        assert_eq!(
            btn2_gp, "",
            "BTN2 must not still list 'B' (face-right): {btn2_gp}",
        );
    }

    #[test]
    fn only_btn1_and_btn2_swap_buttons_on_nintendo() {
        use GamepadButton::*;
        use GamepadFamily::*;
        let (south, east) = (
            Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN),
            Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT),
        );
        assert_eq!(engine_button(ACTION_BTN1, Xbox), south);
        assert_eq!(engine_button(ACTION_BTN2, Xbox), east);
        assert_eq!(engine_button(ACTION_BTN1, Nintendo), east);
        assert_eq!(engine_button(ACTION_BTN2, Nintendo), south);
        for action in ACTION_BTN3..=ACTION_SELECT {
            assert_eq!(
                engine_button(action, Nintendo),
                engine_button(action, Xbox),
                "action {action}",
            );
        }
    }

    #[test]
    fn trigger_2_buttons_have_family_specific_labels() {
        // Xbox 360 surfaces LT/RT as `_TRIGGER_2`; without an explicit
        // arm those fell through to "?". Cover every family so a
        // Switch Pro / DualShock player who binds ZL/L2 sees the right
        // glyph too.
        use GamepadButton::*;
        use GamepadFamily::*;
        assert_eq!(button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, Xbox), "LT");
        assert_eq!(button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Xbox), "RT");
        assert_eq!(
            button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, PlayStation),
            "L2"
        );
        assert_eq!(
            button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, PlayStation),
            "R2"
        );
        assert_eq!(button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, Nintendo), "ZL");
        assert_eq!(button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Nintendo), "ZR");
    }

    #[test]
    fn binding_columns_dedupes_dpad_and_stick_for_directionals() {
        // Dpad button label and stick axis label resolve to the same
        // direction word ("Left", "Up", ...). The Input Test column
        // should show one entry per direction, not two identical ones.
        let keymap = Keymap::default();
        let pad_map = PadMap::default();
        let cols = binding_columns(&Bindings::remapped(&keymap, &pad_map), GamepadFamily::Xbox);
        for action in [ACTION_LEFT, ACTION_RIGHT, ACTION_UP, ACTION_DOWN] {
            let (_, gp) = &cols[action as usize - 1];
            let tokens: Vec<&str> = gp.split(", ").collect();
            let dedup: std::collections::BTreeSet<_> = tokens.iter().copied().collect();
            assert_eq!(
                tokens.len(),
                dedup.len(),
                "directional gamepad column should be deduped: action {action}, raw {gp:?}",
            );
        }
    }

    #[test]
    fn binding_columns_reflects_nintendo_face_swap() {
        let keymap = Keymap::default();
        let pad_map = PadMap::default();
        let cols = binding_columns(
            &Bindings::remapped(&keymap, &pad_map),
            GamepadFamily::Nintendo,
        );
        // BTN1's gamepad column starts with the Nintendo-A label.
        assert!(
            cols[ACTION_BTN1 as usize - 1].1.starts_with("A"),
            "BTN1 should lead with Nintendo's A: {:?}",
            cols[ACTION_BTN1 as usize - 1].1,
        );
        assert!(
            cols[ACTION_BTN2 as usize - 1].1.starts_with("B"),
            "BTN2 should lead with Nintendo's B: {:?}",
            cols[ACTION_BTN2 as usize - 1].1,
        );
    }

    #[test]
    fn input_source_as_str_round_trips_lowercase_names() {
        assert_eq!(InputSource::Keyboard.as_str(), "keyboard");
        assert_eq!(InputSource::Gamepad.as_str(), "gamepad");
    }

    #[test]
    fn gamepad_family_detect_classifies_known_names() {
        // Names captured loosely; matches are case-insensitive
        // substrings since OS/driver text varies. Default falls
        // through to Xbox so Steam Deck and generic pads are right.
        assert_eq!(
            GamepadFamily::detect("Sony DualSense Wireless Controller"),
            GamepadFamily::PlayStation,
        );
        assert_eq!(
            GamepadFamily::detect("PS4 Controller"),
            GamepadFamily::PlayStation,
        );
        assert_eq!(
            GamepadFamily::detect("Nintendo Switch Pro Controller"),
            GamepadFamily::Nintendo,
        );
        assert_eq!(
            GamepadFamily::detect("Joy-Con (L)"),
            GamepadFamily::Nintendo,
        );
        assert_eq!(
            GamepadFamily::detect("Xbox Wireless Controller"),
            GamepadFamily::Xbox,
        );
        assert_eq!(
            GamepadFamily::detect("Generic USB Gamepad"),
            GamepadFamily::Xbox,
        );
    }

    /// Mouse constants must match raylib's enum values, since
    /// `mouse_button_from_u32` casts through them. If raylib renumbers
    /// these in a future release, this test catches it before users hit
    /// silently wrong button mappings.
    #[test]
    fn mouse_constants_match_raylib_enum() {
        assert_eq!(MOUSE_LEFT, MouseButton::MOUSE_BUTTON_LEFT as u32);
        assert_eq!(MOUSE_RIGHT, MouseButton::MOUSE_BUTTON_RIGHT as u32);
        assert_eq!(MOUSE_MIDDLE, MouseButton::MOUSE_BUTTON_MIDDLE as u32);
    }

    #[test]
    fn unknown_mouse_buttons_map_to_none() {
        // 0/1/2 are LEFT/RIGHT/MIDDLE. raylib also defines SIDE/EXTRA/
        // FORWARD/BACK at 3..=6 but Nekomata only exposes the three core
        // buttons; anything past those should miss.
        assert!(mouse_button_from_u32(3).is_none());
        assert!(mouse_button_from_u32(99).is_none());
    }

    /// 1280x720 window with a 320x180 game gives a clean 4x scale, so
    /// the screen center maps to the game center. Spot-check a couple
    /// of corners too.
    #[test]
    fn screen_to_game_at_clean_4x_scale() {
        let (sw, sh) = (1280, 720);
        let res = crate::config::Resolution::DEFAULT;
        assert_eq!(screen_to_game(640.0, 360.0, sw, sh, res, false), (160, 90));
        assert_eq!(screen_to_game(0.0, 0.0, sw, sh, res, false), (0, 0));
        // Pixel just past the right edge: outside the game viewport
        // (game is 320 wide, so 320 itself is one past the last pixel).
        assert_eq!(
            screen_to_game(1280.0, 720.0, sw, sh, res, false),
            (320, 180),
            "should return out-of-range, not clamp"
        );
    }

    /// A non-integer scale window letterboxes either side. Verify the
    /// cursor over a letterbox bar produces a negative x, and that the
    /// game-space center is still hit when the cursor is at the window
    /// center.
    #[test]
    fn screen_to_game_letterbox_yields_out_of_range() {
        // 800x600: width-limited scale = 800/320 = 2.5, height fits
        // 600/180 = 3.33, so scale = 2.5 (non-pixel-perfect). Scaled
        // height = 450, leaving 75px black bars top and bottom.
        let (sw, sh) = (800, 600);
        let res = crate::config::Resolution::DEFAULT;
        let (cx, cy) = screen_to_game(400.0, 300.0, sw, sh, res, false);
        assert_eq!((cx, cy), (160, 90));
        // Click on the top letterbox bar: y should be negative.
        let (_, top_y) = screen_to_game(400.0, 10.0, sw, sh, res, false);
        assert!(top_y < 0, "expected negative y for top bar, got {top_y}");
    }

    /// Pixel-perfect mode floors the scale, so 800x600 (width-limited
    /// scale 2.5) drops to integer 2x. That changes both the game-space
    /// mapping and the size of the letterbox bars.
    #[test]
    fn screen_to_game_pixel_perfect_floors_scale() {
        let (sw, sh) = (800, 600);
        let res = crate::config::Resolution::DEFAULT;
        let (free, _) = screen_to_game(400.0, 300.0, sw, sh, res, false);
        let (pp, _) = screen_to_game(400.0, 300.0, sw, sh, res, true);
        assert_eq!(free, 160);
        assert_eq!(pp, 160, "center stays mapped to game center either way");
        // Off-center: free scale = 2.5, pp scale = 2.0, so a 100px
        // window offset yields different game offsets.
        let (free_x, _) = screen_to_game(500.0, 300.0, sw, sh, res, false);
        let (pp_x, _) = screen_to_game(500.0, 300.0, sw, sh, res, true);
        assert_eq!(free_x, 200);
        assert_eq!(pp_x, 210);
    }

    /// Different game resolution exercises the parameterized math.
    #[test]
    fn screen_to_game_at_custom_resolution() {
        // 480x270 game in a 1920x1080 window: clean 4x scale.
        let (sw, sh) = (1920, 1080);
        let res = crate::config::Resolution { w: 480.0, h: 270.0 };
        assert_eq!(screen_to_game(960.0, 540.0, sw, sh, res, false), (240, 135));
    }

    /// Unfocused, no gamepad slot is polled, so every pad reads as
    /// idle; on refocus every slot is polled again.
    #[test]
    fn gamepad_slots_are_idle_while_unfocused_and_resume_on_focus() {
        assert_eq!(polled_gamepad_slots(false).count(), 0);
        assert_eq!(
            polled_gamepad_slots(true).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
    }

    fn touch_at(x: f32, y: f32) -> Option<TouchPoint> {
        Some(TouchPoint {
            held: true,
            pressed: true,
            released: false,
            pos: (x, y),
        })
    }

    const LETTERBOXED: SampleConfig = SampleConfig {
        res: crate::config::Resolution::DEFAULT,
        pixel_perfect: false,
    };

    /// Touch positions go through the mouse's letterbox inversion: the
    /// 800x600 window centre is the game centre, and the top bar reads
    /// as a negative y.
    #[test]
    fn touch_positions_use_the_mouse_letterbox_inversion() {
        let mut frame: TouchFrame = [None; MAX_TOUCHES];
        frame[0] = touch_at(400.0, 300.0);
        frame[2] = touch_at(400.0, 10.0);
        let mut state = InputState::default();
        state.set_touches(&frame, 800, 600, LETTERBOXED);
        assert_eq!(state.touch(1.0), Some((160, 90)));
        assert_eq!(state.touch(2.0), None);
        let (_, top_y) = state.touch(3.0).unwrap();
        assert!(top_y < 0, "touch on the bar should be outside: {top_y}");
    }

    /// Browser touches arrive as fractions of the canvas box and come out
    /// in window pixels, the space raylib's `GetTouchPosition` uses. All of
    /// them pass through: the 8-point cap belongs to the finger tracker.
    #[test]
    fn browser_touches_scale_to_screen_pixels_and_are_not_capped() {
        let canvas: Vec<CanvasTouch> = (0..10)
            .map(|i| CanvasTouch {
                id: 300 + i,
                x: 0.5,
                y: 0.25,
            })
            .collect();
        let raw = RawTouches::from_canvas(&canvas, 800, 600);
        assert_eq!(raw.as_slice().len(), 10);
        assert_eq!(
            raw.as_slice()[9],
            RawTouch {
                id: 309,
                x: 400.0,
                y: 150.0
            }
        );
    }

    #[test]
    fn touch_edges_read_per_index() {
        let mut frame: TouchFrame = [None; MAX_TOUCHES];
        frame[0] = touch_at(0.0, 0.0);
        frame[1] = Some(TouchPoint {
            held: false,
            pressed: false,
            released: true,
            pos: (8.0, 8.0),
        });
        let mut state = InputState::default();
        state.set_touches(&frame, 1280, 720, LETTERBOXED);
        assert!(state.touch_held(1.0) && state.touch_pressed(1.0));
        assert!(!state.touch_released(1.0));
        assert!(!state.touch_held(2.0) && !state.touch_pressed(2.0));
        assert!(state.touch_released(2.0));
        // The release frame still reports where the finger lifted.
        assert_eq!(state.touch(2.0), Some((2, 2)));
    }

    #[test]
    fn touch_indices_outside_1_to_max_read_as_no_touch() {
        let frame: TouchFrame = [touch_at(0.0, 0.0); MAX_TOUCHES];
        let mut state = InputState::default();
        state.set_touches(&frame, 1280, 720, LETTERBOXED);
        assert!(state.touch(8.0).is_some());
        for i in [0.0, -1.0, 9.0, 1.5, f64::NAN, f64::INFINITY, 1e300] {
            assert_eq!(state.touch(i), None, "index {i}");
            assert!(!state.touch_held(i), "index {i}");
            assert!(!state.touch_pressed(i), "index {i}");
            assert!(!state.touch_released(i), "index {i}");
        }
    }

    fn sampled_with(actions_down: u32, keys_held: u128) -> InputState {
        InputState {
            actions_down,
            actions_pressed: actions_down,
            actions_released: actions_down,
            keys_held,
            keys_pressed: keys_held,
            keys_released: keys_held,
            ..InputState::default()
        }
    }

    #[test]
    fn mouse_scroll_returns_sampled_value() {
        let state = InputState {
            mouse_scroll: 1.5,
            ..InputState::default()
        };
        assert_eq!(state.mouse_scroll(), 1.5);
        let state = InputState {
            mouse_scroll: -2.0,
            ..InputState::default()
        };
        assert_eq!(state.mouse_scroll(), -2.0);
        assert_eq!(InputState::default().mouse_scroll(), 0.0);
    }

    /// Pressing BTN1 to close the menu shouldn't leak into `_update`:
    /// the swallow captures the press, the apply zeros it.
    #[test]
    fn input_swallow_captures_held_actions_and_zeros_them() {
        let btn1_bit = action_bit(ACTION_BTN1);
        let mut sampled = sampled_with(btn1_bit, 0);
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled, true);
        swallow.apply(&mut sampled);
        assert!(!sampled.action_down(ACTION_BTN1));
        assert!(!sampled.action_pressed(ACTION_BTN1));
        assert!(!sampled.action_released(ACTION_BTN1));
    }

    /// Once the player releases the swallowed input, the mask drains
    /// and a fresh press registers as normal.
    #[test]
    fn input_swallow_drains_when_source_releases() {
        let btn1_bit = action_bit(ACTION_BTN1);
        let sampled = sampled_with(btn1_bit, 0);
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled, true);
        // Frame 2: still holding -> stays masked.
        let still_held = sampled_edges(btn1_bit, 0, HOLD);
        swallow.update(&still_held, false);
        assert_eq!(swallow.actions, btn1_bit);
        // Frame 3: released -> mask drains.
        let released = sampled_with(0, 0);
        swallow.update(&released, false);
        assert_eq!(swallow.actions, 0);
        // Frame 4: fresh press passes through.
        let mut new_press = sampled_with(btn1_bit, 0);
        swallow.update(&new_press, false);
        swallow.apply(&mut new_press);
        assert!(new_press.action_pressed(ACTION_BTN1));
    }

    /// Inputs the player wasn't holding don't get masked, even when
    /// the menu is open.
    #[test]
    fn input_swallow_only_masks_currently_held_inputs() {
        let btn1_bit = action_bit(ACTION_BTN1);
        let left_bit = action_bit(ACTION_LEFT);
        // Player holds BTN1 to close the menu; nothing else is down.
        let mut close_frame = sampled_with(btn1_bit, 0);
        let mut swallow = InputSwallow::new();
        swallow.update(&close_frame, true);
        swallow.apply(&mut close_frame);
        // Next frame: BTN1 still held, but they tap LEFT to move.
        let mut next = InputState {
            actions_down: btn1_bit | left_bit,
            actions_pressed: left_bit,
            ..InputState::default()
        };
        swallow.update(&next, false);
        swallow.apply(&mut next);
        assert!(!next.action_pressed(ACTION_BTN1));
        assert!(next.action_pressed(ACTION_LEFT));
    }

    fn sampled_with_touches(points: &[(usize, bool, bool, bool)]) -> InputState {
        let mut frame: TouchFrame = [None; MAX_TOUCHES];
        for &(i, held, pressed, released) in points {
            frame[i - 1] = Some(TouchPoint {
                held,
                pressed,
                released,
                pos: (0.0, 0.0),
            });
        }
        let mut state = InputState::default();
        state.set_touches(&frame, 1280, 720, LETTERBOXED);
        state
    }

    const HOLD: (bool, bool, bool) = (true, false, false);
    const PRESS: (bool, bool, bool) = (true, true, false);
    const LIFT: (bool, bool, bool) = (false, false, true);

    fn at(i: usize, (h, p, r): (bool, bool, bool)) -> (usize, bool, bool, bool) {
        (i, h, p, r)
    }

    /// A finger held as the pause menu closes stays hidden from the game
    /// until it lifts, release edge included; a fresh press on the same
    /// index afterwards registers.
    #[test]
    fn input_swallow_masks_held_touch_points_until_they_lift() {
        let mut swallow = InputSwallow::new();
        let mut closing = sampled_with_touches(&[at(1, HOLD)]);
        swallow.update(&closing, true);
        swallow.apply(&mut closing);
        assert_eq!(closing.touch(1.0), None);

        let mut held = sampled_with_touches(&[at(1, HOLD)]);
        swallow.update(&held, false);
        swallow.apply(&mut held);
        assert!(!held.touch_held(1.0));

        let mut lifting = sampled_with_touches(&[at(1, LIFT)]);
        swallow.update(&lifting, false);
        swallow.apply(&mut lifting);
        assert!(!lifting.touch_released(1.0));
        assert_eq!(lifting.touch(1.0), None);

        let mut fresh = sampled_with_touches(&[at(1, PRESS)]);
        swallow.update(&fresh, false);
        swallow.apply(&mut fresh);
        assert!(fresh.touch_pressed(1.0));
    }

    /// The tracker hands out a released index again on the very next
    /// frame; that new finger must not inherit the old finger's mask.
    #[test]
    fn input_swallow_lets_a_new_finger_through_right_after_a_lift() {
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled_with_touches(&[at(1, HOLD)]), true);
        swallow.update(&sampled_with_touches(&[at(1, LIFT)]), false);
        let mut fresh = sampled_with_touches(&[at(1, PRESS)]);
        swallow.update(&fresh, false);
        swallow.apply(&mut fresh);
        assert!(fresh.touch_pressed(1.0));
    }

    fn overlay(held: u32, pressed: u32, released: u32, owned: u8) -> OverlayPresses {
        OverlayPresses {
            held,
            pressed,
            released,
            owned,
            owns_mouse: false,
            pause_pressed: false,
            sticks: [None; 2],
        }
    }

    /// Overlay presses read through `input.held` / `pressed` /
    /// `released` alongside keys and pads.
    #[test]
    fn overlay_presses_join_the_action_bits() {
        let mut state = sampled_with(action_bit(ACTION_LEFT), 0);
        let btn1 = action_bit(ACTION_BTN1);
        let up = action_bit(ACTION_UP);
        state.apply_overlay(&overlay(btn1, btn1, up, 0));
        assert!(state.action_down(ACTION_LEFT));
        assert!(state.action_down(ACTION_BTN1) && state.action_pressed(ACTION_BTN1));
        assert!(state.action_released(ACTION_UP));
        assert!(!state.action_down(ACTION_UP));
    }

    /// The overlay's d-pad re-reads stick 1 and leaves the arrows on
    /// stick 2 alone.
    #[test]
    fn overlay_directions_refresh_stick_one_and_keep_the_arrows() {
        let mut state = InputState::with_sticks_for_test([(0.0, 0.0), (1.0, 0.0)]);
        state.apply_overlay(&overlay(action_bit(ACTION_UP), 0, 0, 0));
        assert_eq!(state.stick(1.0), Some((0.0, -1.0)));
        assert_eq!(state.stick(2.0), Some((1.0, 0.0)));
    }

    /// A finger on the right touch stick is stick 2, over the arrows; with
    /// no finger on it the arrows stay.
    #[test]
    fn the_right_touch_stick_drives_stick_two() {
        let mut state = InputState::with_sticks_for_test([(0.0, 0.0), (1.0, 0.0)]);
        state.apply_overlay(&OverlayPresses {
            sticks: [None, Some((0.25, -0.5))],
            ..overlay(action_bit(ACTION_UP), 0, 0, 0b1)
        });
        assert_eq!(state.stick(1.0), Some((0.0, -1.0)));
        assert_eq!(state.stick(2.0), Some((0.25, -0.5)));
        let mut resting = InputState::with_sticks_for_test([(0.0, 0.0), (1.0, 0.0)]);
        resting.apply_overlay(&overlay(0, 0, 0, 0));
        assert_eq!(resting.stick(2.0), Some((1.0, 0.0)));
    }

    /// A finger on the left touch stick is stick 1, as far as it's tilted:
    /// the directions it holds don't make it a full one.
    #[test]
    fn the_left_touch_stick_drives_stick_one_with_its_own_tilt() {
        for last_source in [InputSource::Keyboard, InputSource::Gamepad] {
            let mut state = InputState {
                last_source,
                ..InputState::with_sticks_for_test([(-1.0, 0.0), (1.0, 0.0)])
            };
            state.apply_overlay(&OverlayPresses {
                sticks: [Some((0.25, 0.0)), None],
                ..overlay(action_bit(ACTION_RIGHT), 0, 0, 0b1)
            });
            assert_eq!(state.stick(1.0), Some((0.25, 0.0)));
            assert_eq!(state.stick(2.0), Some((1.0, 0.0)));
            assert!(state.action_down(ACTION_RIGHT));
        }
    }

    /// A finger on the right touch stick wins over a pad's right stick too.
    #[test]
    fn the_right_touch_stick_wins_over_a_pad() {
        let mut state = InputState {
            last_source: InputSource::Gamepad,
            ..InputState::with_sticks_for_test([(0.5, 0.0), (0.0, 1.0)])
        };
        state.apply_overlay(&OverlayPresses {
            sticks: [None, Some((-1.0, 0.0))],
            ..overlay(0, 0, 0, 0b1)
        });
        assert_eq!(state.stick(1.0), Some((0.5, 0.0)));
        assert_eq!(state.stick(2.0), Some((-1.0, 0.0)));
        assert_eq!(state.last_source(), InputSource::Gamepad);
    }

    #[test]
    fn overlay_owned_fingers_are_hidden_from_input_touch() {
        let mut state = sampled_with_touches(&[at(1, PRESS), at(2, HOLD), at(3, LIFT)]);
        state.apply_overlay(&overlay(0, 0, 0, 0b101));
        assert_eq!(state.touch(1.0), None);
        assert!(state.touch_held(2.0));
        assert!(!state.touch_released(3.0));
    }

    #[test]
    fn an_overlay_owning_the_mouse_finger_hides_the_left_button() {
        let mut state = InputState {
            mouse_left_down: true,
            mouse_left_pressed: true,
            mouse_left_released: true,
            mouse_right_down: true,
            ..InputState::default()
        };
        state.apply_overlay(&overlay(0, 0, 0, 0));
        assert!(state.mouse_button_down(MOUSE_LEFT));
        state.apply_overlay(&OverlayPresses {
            owns_mouse: true,
            ..OverlayPresses::default()
        });
        assert!(!state.mouse_button_down(MOUSE_LEFT));
        assert!(!state.mouse_button_pressed(MOUSE_LEFT));
        assert!(!state.mouse_button_released(MOUSE_LEFT));
        assert!(state.mouse_button_down(MOUSE_RIGHT));
    }

    /// An overlay button held as the pause menu closes is swallowed
    /// like a gamepad button, because it is folded in first.
    #[test]
    fn input_swallow_masks_overlay_actions_held_at_close() {
        let btn1 = action_bit(ACTION_BTN1);
        let mut swallow = InputSwallow::new();
        let mut closing = sampled_with(0, 0);
        closing.apply_overlay(&overlay(btn1, 0, 0, 0b1));
        swallow.update(&closing, true);
        let mut next = sampled_with(0, 0);
        next.apply_overlay(&overlay(btn1, 0, 0, 0b1));
        swallow.update(&next, false);
        swallow.apply(&mut next);
        assert!(!next.action_down(ACTION_BTN1));
        // Lifted, then a fresh press reaches the game.
        let mut lifted = sampled_with(0, 0);
        lifted.apply_overlay(&overlay(0, 0, btn1, 0b1));
        swallow.update(&lifted, false);
        swallow.apply(&mut lifted);
        assert!(!lifted.action_released(ACTION_BTN1));
        let mut again = sampled_with(0, 0);
        again.apply_overlay(&overlay(btn1, btn1, 0, 0b1));
        swallow.update(&again, false);
        swallow.apply(&mut again);
        assert!(again.action_pressed(ACTION_BTN1));
    }

    /// A finger that lands after the menu closed isn't masked, even
    /// while a swallowed finger is still down.
    #[test]
    fn input_swallow_only_masks_touch_points_held_at_close() {
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled_with_touches(&[at(1, HOLD)]), true);
        let mut next = sampled_with_touches(&[at(1, HOLD), at(2, PRESS)]);
        swallow.update(&next, false);
        swallow.apply(&mut next);
        assert!(!next.touch_held(1.0));
        assert!(next.touch_pressed(2.0));
    }

    /// One frame with an action, a key and the left mouse button all in
    /// the same `(down, pressed, released)` phase.
    fn sampled_edges(
        action: u32,
        key: u128,
        (down, pressed, released): (bool, bool, bool),
    ) -> InputState {
        let a = |on: bool| if on { action } else { 0 };
        let k = |on: bool| if on { key } else { 0 };
        InputState {
            actions_down: a(down),
            actions_pressed: a(pressed),
            actions_released: a(released),
            keys_held: k(down),
            keys_pressed: k(pressed),
            keys_released: k(released),
            mouse_left_down: down,
            mouse_left_pressed: pressed,
            mouse_left_released: released,
            ..InputState::default()
        }
    }

    /// An input held as the menu closes stays hidden through the frame
    /// it lifts: the game never saw it go down, so it mustn't see it go
    /// up either. A fresh press on the very next frame reaches the game.
    #[test]
    fn input_swallow_hides_the_release_edge_of_swallowed_inputs() {
        let btn1 = action_bit(ACTION_BTN1);
        let key = 0b100u128;
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled_edges(btn1, key, HOLD), true);

        let mut lifting = sampled_edges(btn1, key, LIFT);
        swallow.update(&lifting, false);
        swallow.apply(&mut lifting);
        assert!(!lifting.action_released(ACTION_BTN1));
        assert_eq!(lifting.keys_released, 0);
        assert!(!lifting.mouse_button_released(MOUSE_LEFT));

        let mut fresh = sampled_edges(btn1, key, PRESS);
        swallow.update(&fresh, false);
        swallow.apply(&mut fresh);
        assert!(fresh.action_pressed(ACTION_BTN1) && fresh.action_down(ACTION_BTN1));
        assert_eq!(fresh.keys_pressed, key);
        assert!(fresh.mouse_button_pressed(MOUSE_LEFT));
    }

    /// Raw `input.key_*` reads also need masking so a game that polls
    /// keys directly doesn't see the close key fire.
    #[test]
    fn input_swallow_masks_key_table_bits() {
        let mut sampled = sampled_with(0, 0b101);
        let mut swallow = InputSwallow::new();
        swallow.update(&sampled, true);
        swallow.apply(&mut sampled);
        assert_eq!(sampled.keys_held, 0);
        assert_eq!(sampled.keys_pressed, 0);
        assert_eq!(sampled.keys_released, 0);
    }
}

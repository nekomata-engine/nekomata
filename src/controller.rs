//! Binding resolution, split like touch: sampling reads raylib into a
//! raw [`ControllerFrame`] (keys and pad buttons down, pressed and
//! released, axis values and the controller family per pad), and
//! [`resolve`] turns that frame and the [`Bindings`] into the
//! [`ResolvedInput`] for one frame. Sampling knows nothing about
//! bindings; resolution never touches raylib, so tests feed it frames
//! built by hand. Last frame's sticks and triggers, which the edges and
//! the trigger rule compare against, live in an [`AnalogHistory`] rolled
//! forward from the same frame.

use crate::bindings::Bindings;
use crate::input::{
    ACTION_DOWN, ACTION_L2, ACTION_LEFT, ACTION_R2, ACTION_RIGHT, ACTION_UP, BINDINGS, Binding,
    GamepadFamily, InputSource, KEY_TABLE, MAX_GAMEPADS, STICK_DEADZONE, TRIGGER_AXES,
    TRIGGER_BUTTONS, action_bit, polled_gamepad_slots,
};
use crate::keymap::KEY_LABELS;
use sola_raylib::prelude::*;

/// A set of keyboard keys, by raylib key code. Codes run below 384.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct KeySet([u128; 3]);

impl KeySet {
    fn slot(k: KeyboardKey) -> Option<(usize, u32)> {
        let code = usize::try_from(k as i32).ok()?;
        (code < 384).then_some((code / 128, (code % 128) as u32))
    }

    pub fn insert(&mut self, k: KeyboardKey) {
        if let Some((word, bit)) = Self::slot(k) {
            self.0[word] |= 1 << bit;
        }
    }

    pub fn contains(&self, k: KeyboardKey) -> bool {
        Self::slot(k).is_some_and(|(word, bit)| self.0[word] & (1 << bit) != 0)
    }
}

/// A set of gamepad buttons, by raylib button code (0..=17).
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct ButtonSet(u32);

impl ButtonSet {
    pub fn insert(&mut self, b: GamepadButton) {
        self.0 |= 1 << (b as u32);
    }

    pub fn contains(&self, b: GamepadButton) -> bool {
        self.0 & (1 << (b as u32)) != 0
    }
}

/// Every gamepad button raylib reports, read into each [`PadFrame`].
const ALL_BUTTONS: [GamepadButton; 17] = [
    GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_UP,
    GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_RIGHT,
    GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_DOWN,
    GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_LEFT,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
    GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1,
    GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
    GamepadButton::GAMEPAD_BUTTON_MIDDLE_LEFT,
    GamepadButton::GAMEPAD_BUTTON_MIDDLE,
    GamepadButton::GAMEPAD_BUTTON_MIDDLE_RIGHT,
    GamepadButton::GAMEPAD_BUTTON_LEFT_THUMB,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_THUMB,
];

/// Every gamepad axis raylib reports, in raylib order, so
/// `axes[axis as usize]` reads one. Sticks run `-1..1`; raylib reports
/// triggers `-1` (released) to `1` (fully pulled).
const ALL_AXES: [GamepadAxis; 6] = [
    GamepadAxis::GAMEPAD_AXIS_LEFT_X,
    GamepadAxis::GAMEPAD_AXIS_LEFT_Y,
    GamepadAxis::GAMEPAD_AXIS_RIGHT_X,
    GamepadAxis::GAMEPAD_AXIS_RIGHT_Y,
    GamepadAxis::GAMEPAD_AXIS_LEFT_TRIGGER,
    GamepadAxis::GAMEPAD_AXIS_RIGHT_TRIGGER,
];

/// One gamepad slot as raylib reported it this frame.
#[derive(Default, Copy, Clone, Debug, PartialEq)]
pub struct PadFrame {
    /// A pad is plugged into this slot.
    pub available: bool,
    /// Family detected from the pad's name; `None` when raylib has no
    /// name for the slot.
    pub family: Option<GamepadFamily>,
    pub buttons_down: ButtonSet,
    pub buttons_pressed: ButtonSet,
    pub buttons_released: ButtonSet,
    /// Indexed by `GamepadAxis as usize`.
    pub axes: [f32; 6],
}

impl PadFrame {
    pub fn axis(&self, axis: GamepadAxis) -> f32 {
        self.axes.get(axis as usize).copied().unwrap_or(0.0)
    }
}

/// The raw controller frame: everything binding resolution reads,
/// sampled from raylib once per frame with no binding logic applied.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ControllerFrame {
    /// The window has focus. Pads are ignored while it doesn't, so a
    /// controller used in another app can't drive the game.
    pub focused: bool,
    pub keys_down: KeySet,
    pub keys_pressed: KeySet,
    pub keys_released: KeySet,
    pub pads: [PadFrame; MAX_GAMEPADS as usize],
}

impl Default for ControllerFrame {
    /// A focused window with nothing held and no pads plugged in.
    fn default() -> Self {
        Self {
            focused: true,
            keys_down: KeySet::default(),
            keys_pressed: KeySet::default(),
            keys_released: KeySet::default(),
            pads: [PadFrame::default(); MAX_GAMEPADS as usize],
        }
    }
}

impl ControllerFrame {
    /// Reads raylib into a frame: every key in `KEY_TABLE` and every
    /// one a player can bind, and every button and axis of every slot.
    pub fn sample(rl: &RaylibHandle) -> Self {
        let mut frame = Self {
            focused: rl.is_window_focused(),
            ..Self::default()
        };
        let keys = KEY_TABLE
            .iter()
            .map(|(_, k)| *k)
            .chain(KEY_LABELS.iter().map(|(k, _)| *k));
        for k in keys {
            if rl.is_key_down(k) {
                frame.keys_down.insert(k);
            }
            if rl.is_key_pressed(k) {
                frame.keys_pressed.insert(k);
            }
            if rl.is_key_released(k) {
                frame.keys_released.insert(k);
            }
        }
        for (slot, pad) in frame.pads.iter_mut().enumerate() {
            let slot = slot as i32;
            pad.family = rl.get_gamepad_name(slot).map(|n| GamepadFamily::detect(&n));
            pad.available = rl.is_gamepad_available(slot);
            if !pad.available {
                continue;
            }
            for b in ALL_BUTTONS {
                if rl.is_gamepad_button_down(slot, b) {
                    pad.buttons_down.insert(b);
                }
                if rl.is_gamepad_button_pressed(slot, b) {
                    pad.buttons_pressed.insert(b);
                }
                if rl.is_gamepad_button_released(slot, b) {
                    pad.buttons_released.insert(b);
                }
            }
            for a in ALL_AXES {
                pad.axes[a as usize] = rl.get_gamepad_axis_movement(slot, a);
            }
        }
        frame
    }

    /// Family of one slot, defaulting when its name is unknown.
    pub fn pad_family(&self, pad: i32) -> GamepadFamily {
        self.pads
            .get(pad as usize)
            .and_then(|p| p.family)
            .unwrap_or_default()
    }

    /// The active controller family: the lowest plugged-in slot with a
    /// known name. Multiple pads are rare in practice, so this keeps
    /// glyphs stable as long as a single pad is in use.
    pub fn active_family(&self) -> GamepadFamily {
        self.pads
            .iter()
            .find(|p| p.available && p.family.is_some())
            .and_then(|p| p.family)
            .unwrap_or_default()
    }

    /// Slots whose buttons and axes drive actions this frame.
    fn polled_pads(&self) -> impl Iterator<Item = (i32, &PadFrame)> {
        polled_gamepad_slots(self.focused)
            .map(|slot| (slot, &self.pads[slot as usize]))
            .filter(|(_, p)| p.available)
    }

    /// The polled pad at `slot`, if it is one this frame.
    fn polled_pad(&self, slot: Option<i32>) -> Option<(i32, &PadFrame)> {
        let slot = slot?;
        self.polled_pads().find(|(s, _)| *s == slot)
    }
}

/// What each pad's analog inputs read at the end of last frame, carried
/// into the next one: the left stick (for the direction edges), both
/// triggers in `0..1` (for the `L2`/`R2` edges), and whether each
/// trigger axis is live. raylib leaves an axis the platform never
/// reports at exactly `0.0` (every pad on the web, Android before its
/// first motion event), which would read as a half-pulled trigger. A
/// trigger axis turns live once it reads anything else; an analog one
/// rests at `-1` from its first frame.
///
/// [`AnalogHistory::record`] rolls a frame in once per frame, *after*
/// that frame's input is resolved, so next frame compares against what
/// was true at this frame's end. It only reads the [`ControllerFrame`],
/// never raylib.
#[derive(Default, Copy, Clone, Debug, PartialEq)]
pub struct AnalogHistory {
    left_stick: [[f32; 2]; MAX_GAMEPADS as usize],
    triggers: [[f32; 2]; MAX_GAMEPADS as usize],
    trigger_live: [[bool; 2]; MAX_GAMEPADS as usize],
}

impl AnalogHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Test-only history whose last-frame left stick on `pad` read
    /// `(x, y)`.
    #[cfg(test)]
    pub fn with_left_stick(pad: i32, x: f32, y: f32) -> Self {
        let mut t = Self::new();
        t.left_stick[pad as usize] = [x, y];
        t
    }

    /// Test-only history whose triggers on `pad` are live and read
    /// `values` (`0..1`) last frame.
    #[cfg(test)]
    pub fn with_triggers(pad: i32, values: [f32; 2]) -> Self {
        let mut t = Self::new();
        t.triggers[pad as usize] = values;
        t.trigger_live[pad as usize] = [true; 2];
        t
    }

    /// Trigger `side` (0 = left, 1 = right) on `pad` has reported an
    /// axis value, so its axis is trusted over its button.
    pub fn trigger_live(&self, pad: i32, side: usize) -> bool {
        self.trigger_live[pad as usize][side]
    }

    /// Trigger `side` on `pad` last frame, `0..1`.
    fn trigger_was(&self, pad: i32, side: usize) -> f32 {
        self.triggers[pad as usize][side]
    }

    /// Last frame's left stick on `pad` was past the deadzone in
    /// `sign`'s direction on `axis`. Other axes never were.
    fn was_past(&self, pad: i32, axis: GamepadAxis, sign: i8) -> bool {
        let i = match axis {
            GamepadAxis::GAMEPAD_AXIS_LEFT_X => 0,
            GamepadAxis::GAMEPAD_AXIS_LEFT_Y => 1,
            _ => return false,
        };
        axis_past(self.left_stick[pad as usize][i], sign)
    }

    /// Rolls `frame` in as last frame. An unplugged slot forgets
    /// everything, so a pad plugged in later starts fresh.
    pub fn record(&mut self, frame: &ControllerFrame) {
        for (i, pad) in frame.pads.iter().enumerate() {
            if !pad.available {
                self.left_stick[i] = [0.0; 2];
                self.triggers[i] = [0.0; 2];
                self.trigger_live[i] = [false; 2];
                continue;
            }
            let slot = i as i32;
            let live = [0, 1].map(|side| trigger_live(pad, slot, self, side));
            let triggers = [0, 1].map(|side| pad_trigger(pad, slot, self, side));
            self.left_stick[i] = [
                pad.axis(GamepadAxis::GAMEPAD_AXIS_LEFT_X),
                pad.axis(GamepadAxis::GAMEPAD_AXIS_LEFT_Y),
            ];
            self.triggers[i] = triggers;
            self.trigger_live[i] = live;
        }
    }
}

/// One frame's resolved input. Action fields are bitmasks indexed by
/// `action - 1` (see `input::action_bit`). Stick and trigger values are
/// resolved separately, by [`resolve_analog`].
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct ResolvedInput {
    pub actions_down: u32,
    pub actions_pressed: u32,
    pub actions_released: u32,
}

impl ResolvedInput {
    /// Asks `fires` for each action at each edge.
    fn from_bindings(fires: impl Fn(u32, &Binding, Edge) -> bool) -> Self {
        let mut out = Self::default();
        for (i, b) in BINDINGS.iter().enumerate() {
            let action = (i + 1) as u32;
            let bit = |edge| u32::from(fires(action, b, edge)) << i;
            out.actions_down |= bit(Edge::Down);
            out.actions_pressed |= bit(Edge::Pressed);
            out.actions_released |= bit(Edge::Released);
        }
        out
    }

    /// The actions either input fires.
    fn union(self, other: Self) -> Self {
        Self {
            actions_down: self.actions_down | other.actions_down,
            actions_pressed: self.actions_pressed | other.actions_pressed,
            actions_released: self.actions_released | other.actions_released,
        }
    }

    /// Hides the actions in `mask` (bit `i` = action `i + 1`).
    pub fn without(self, mask: u32) -> Self {
        Self {
            actions_down: self.actions_down & !mask,
            actions_pressed: self.actions_pressed & !mask,
            actions_released: self.actions_released & !mask,
        }
    }

    fn bit(mask: u32, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .is_some_and(|i| mask & (1 << i) != 0)
    }

    pub fn down(&self, action: u32) -> bool {
        Self::bit(self.actions_down, action)
    }

    pub fn pressed(&self, action: u32) -> bool {
        Self::bit(self.actions_pressed, action)
    }

    pub fn released(&self, action: u32) -> bool {
        Self::bit(self.actions_released, action)
    }
}

/// Which state of a binding an action bit reports.
#[derive(Copy, Clone)]
enum Edge {
    Down,
    Pressed,
    Released,
}

impl Edge {
    fn keys(self, f: &ControllerFrame) -> &KeySet {
        match self {
            Edge::Down => &f.keys_down,
            Edge::Pressed => &f.keys_pressed,
            Edge::Released => &f.keys_released,
        }
    }

    fn buttons(self, p: &PadFrame) -> &ButtonSet {
        match self {
            Edge::Down => &p.buttons_down,
            Edge::Pressed => &p.buttons_pressed,
            Edge::Released => &p.buttons_released,
        }
    }

    /// A stick direction is down past the deadzone, pressed the frame it
    /// crosses out, and released the frame it falls back in, compared
    /// against `prev`'s reading from last frame.
    fn axis(self, now_past: bool, was_past: bool) -> bool {
        match self {
            Edge::Down => now_past,
            Edge::Pressed => now_past && !was_past,
            Edge::Released => !now_past && was_past,
        }
    }
}

/// True when `v` is past the deadzone in `sign`'s direction.
pub(crate) fn axis_past(v: f32, sign: i8) -> bool {
    (sign < 0 && v < -STICK_DEADZONE) || (sign > 0 && v > STICK_DEADZONE)
}

/// Resolves the frame into action bits: every device's actions together,
/// whichever **player** each belongs to. The keyboard's come from
/// [`resolve_keys`] and each pad's from [`resolve_pad`]. `prev` holds last
/// frame's stick readings for the stick edges.
pub fn resolve(
    frame: &ControllerFrame,
    bindings: &Bindings,
    prev: &AnalogHistory,
) -> ResolvedInput {
    frame
        .polled_pads()
        .map(|(slot, _)| resolve_pad(frame, bindings, prev, slot))
        .fold(resolve_keys(frame, bindings), ResolvedInput::union)
}

/// The actions the keyboard fires.
pub fn resolve_keys(frame: &ControllerFrame, bindings: &Bindings) -> ResolvedInput {
    ResolvedInput::from_bindings(|action, _, edge| {
        bindings
            .key(action)
            .is_some_and(|k| edge.keys(frame).contains(k))
    })
}

/// The actions the pad at `slot` fires; none when it isn't polled this
/// frame. Buttons follow the pad's own family, so a Switch Pro at slot 2
/// fires BTN1 from its A button even with an Xbox pad in slot 0. Bindings
/// only move buttons: the left stick always fires the directions.
pub fn resolve_pad(
    frame: &ControllerFrame,
    bindings: &Bindings,
    prev: &AnalogHistory,
    slot: i32,
) -> ResolvedInput {
    let Some((slot, pad)) = frame.polled_pad(Some(slot)) else {
        return ResolvedInput::default();
    };
    ResolvedInput::from_bindings(|action, b, edge| {
        bindings
            .button(action, pad.family.unwrap_or_default())
            .is_some_and(|btn| pad_button_fires(pad, slot, prev, btn, edge))
            || b.axes.iter().any(|(axis, sign)| {
                edge.axis(
                    axis_past(pad.axis(*axis), *sign),
                    prev.was_past(slot, *axis, *sign),
                )
            })
    })
}

/// A pad button's state at `edge`. The `L2`/`R2` buttons are read from
/// the trigger instead, down at [`TRIGGER_THRESHOLD`] or more, so an
/// analog trigger fires at half pull rather than raylib's own button
/// threshold. Edges compare against last frame's trigger in `prev`.
fn pad_button_fires(
    pad: &PadFrame,
    slot: i32,
    prev: &AnalogHistory,
    btn: GamepadButton,
    edge: Edge,
) -> bool {
    match TRIGGER_BUTTONS.iter().position(|t| *t == btn) {
        Some(side) => edge.axis(
            pad_trigger(pad, slot, prev, side) >= TRIGGER_THRESHOLD,
            prev.trigger_was(slot, side) >= TRIGGER_THRESHOLD,
        ),
        None => edge.buttons(pad).contains(btn),
    }
}

/// The first of `buttons` pressed this frame on any polled pad, in
/// `buttons` order, for the pad capture. Triggers press when they cross
/// [`TRIGGER_THRESHOLD`], the same point at which they fire `L2`/`R2`.
pub fn first_pressed_button(
    frame: &ControllerFrame,
    prev: &AnalogHistory,
    buttons: &[GamepadButton],
) -> Option<GamepadButton> {
    frame.polled_pads().find_map(|(slot, pad)| {
        buttons
            .iter()
            .copied()
            .find(|b| pad_button_fires(pad, slot, prev, *b, Edge::Pressed))
    })
}

/// How far a trigger must be pulled (`0..1`) to fire `L2`/`R2`.
pub const TRIGGER_THRESHOLD: f32 = 0.5;

/// Trigger `side` (0 = left, 1 = right) on one pad, `0..1`.
fn pad_trigger(pad: &PadFrame, slot: i32, prev: &AnalogHistory, side: usize) -> f32 {
    trigger_value(
        pad.axis(TRIGGER_AXES[side]),
        pad.buttons_down.contains(TRIGGER_BUTTONS[side]),
        trigger_live(pad, slot, prev, side),
    )
}

/// Trigger `side`'s axis on one pad is live: it was already, or it
/// reads anything but raylib's unreported `0.0` this frame.
fn trigger_live(pad: &PadFrame, slot: i32, prev: &AnalogHistory, side: usize) -> bool {
    prev.trigger_live(slot, side) || pad.axis(TRIGGER_AXES[side]) != 0.0
}

/// A trigger's value in `0..1` from raylib's axis (`-1` released to `1`
/// fully pulled) and its digital button. `live` says the axis has
/// reported a value (see [`AnalogHistory`]); a dead axis reads its
/// button as 0 or 1. A pad that reports its triggers only as buttons
/// leaves the axis at rest, so a pressed button with the axis under the
/// threshold reads 1 too. raylib only sets the button itself past the
/// threshold, so that never clips a real analog pull.
pub fn trigger_value(raw: f32, button_down: bool, live: bool) -> f32 {
    let analog = if live {
        ((raw + 1.0) / 2.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if button_down && analog < TRIGGER_THRESHOLD {
        1.0
    } else {
        analog
    }
}

/// One stick's position, `x, y` in `-1..1`; `y` grows downward.
pub type Stick = (f32, f32);

/// One frame's sticks and triggers, as `input.stick(n)` and
/// `input.trigger(n)` read them: sticks left then right, triggers left
/// then right in `0..1`.
#[derive(Default, Copy, Clone, Debug, PartialEq)]
pub struct Analog {
    pub sticks: [Stick; 2],
    pub triggers: [f32; 2],
}

impl Analog {
    /// Stick `n` (1 = left, 2 = right) as `x, y` in `-1..1`, or `None`
    /// for any other `n`.
    pub fn stick(&self, n: f64) -> Option<Stick> {
        left_or_right(self.sticks, n)
    }

    /// Trigger `n` (1 = left, 2 = right) in `0..1`, or `None` for any
    /// other `n`.
    pub fn trigger(&self, n: f64) -> Option<f32> {
        left_or_right(self.triggers, n)
    }

    /// These values, with each **touch stick** a finger holds (left, then
    /// right) in place of its stick.
    pub fn with_touch_sticks(mut self, held: [Option<Stick>; 2]) -> Self {
        for (stick, held) in self.sticks.iter_mut().zip(held) {
            *stick = held.unwrap_or(*stick);
        }
        self
    }
}

fn left_or_right<T: Copy>([left, right]: [T; 2], n: f64) -> Option<T> {
    match n {
        1.0 => Some(left),
        2.0 => Some(right),
        _ => None,
    }
}

/// Resolves the sticks and triggers. When the last source is a pad,
/// they read that pad (`pad`, the slot that drives the glyphs): sticks
/// through [`radial_deadzone`], triggers through [`trigger_value`] with
/// `prev`'s liveness. An unplugged or unfocused pad reads rest. Any
/// other source reads [`action_analog`], with stick 2 on the arrow keys
/// ([`arrow_stick`]).
pub fn resolve_analog(
    frame: &ControllerFrame,
    bindings: &Bindings,
    prev: &AnalogHistory,
    source: InputSource,
    pad: Option<i32>,
    actions_down: u32,
) -> Analog {
    if let Some(fallback) = action_analog(source, actions_down, arrow_stick(frame, bindings)) {
        return fallback;
    }
    pad.map_or_else(Analog::default, |slot| pad_analog(frame, prev, slot))
}

/// The sticks and triggers of the pad at `slot`; at rest when it isn't
/// polled this frame.
pub fn pad_analog(frame: &ControllerFrame, prev: &AnalogHistory, slot: i32) -> Analog {
    let Some((slot, p)) = frame.polled_pad(Some(slot)) else {
        return Analog::default();
    };
    let stick = |x, y| radial_deadzone(p.axis(x), p.axis(y));
    Analog {
        sticks: [
            stick(
                GamepadAxis::GAMEPAD_AXIS_LEFT_X,
                GamepadAxis::GAMEPAD_AXIS_LEFT_Y,
            ),
            stick(
                GamepadAxis::GAMEPAD_AXIS_RIGHT_X,
                GamepadAxis::GAMEPAD_AXIS_RIGHT_Y,
            ),
        ],
        triggers: [0, 1].map(|side| pad_trigger(p, slot, prev, side)),
    }
}

/// The keyboard and touch fallback, read from the held actions: stick 1
/// is [`direction_stick`], stick 2 is `arrows` (the keyboard's
/// [`arrow_stick`]; it rests on touch until a **touch stick**
/// overrides it), and each trigger reads 1 while its `L2`/`R2`
/// action is held. `None` when `source` is a pad, whose axes are read
/// instead. Touch-overlay presses join
/// `actions_down` after sampling, so the session re-applies this then.
pub fn action_analog(source: InputSource, actions_down: u32, arrows: Stick) -> Option<Analog> {
    (source != InputSource::Gamepad).then(|| held_analog(actions_down, arrows))
}

/// Sticks and triggers read from held actions: `arrows` is stick 2.
pub fn held_analog(actions_down: u32, arrows: Stick) -> Analog {
    Analog {
        sticks: [direction_stick(actions_down), arrows],
        triggers: [ACTION_L2, ACTION_R2]
            .map(|a| f32::from(u8::from(actions_down & action_bit(a) != 0))),
    }
}

/// Applies the radial deadzone: a stick within [`STICK_DEADZONE`] of the
/// centre reads exactly `0, 0`, and the range past it is rescaled to
/// `0..1` along the same heading, capped at magnitude 1.
pub fn radial_deadzone(x: f32, y: f32) -> Stick {
    let m = x.hypot(y);
    if m <= STICK_DEADZONE {
        return (0.0, 0.0);
    }
    let scaled = ((m - STICK_DEADZONE) / (1.0 - STICK_DEADZONE)).min(1.0);
    (x / m * scaled, y / m * scaled)
}

/// The stick fallback for keyboard and touch: the held direction actions
/// as `±1`, a diagonal normalised to length 1.
pub fn direction_stick(actions_down: u32) -> Stick {
    let held = |a| actions_down & action_bit(a) != 0;
    digital_stick([ACTION_LEFT, ACTION_RIGHT, ACTION_UP, ACTION_DOWN].map(held))
}

/// The arrow keys, left, right, up, down. They fire no action: on
/// keyboard they are stick 2 ([`arrow_stick`]), and they navigate the
/// pause menu. Not remappable, but bindable: an arrow bound to an action
/// is that action's key only.
pub const ARROW_KEYS: [KeyboardKey; 4] = [
    KeyboardKey::KEY_LEFT,
    KeyboardKey::KEY_RIGHT,
    KeyboardKey::KEY_UP,
    KeyboardKey::KEY_DOWN,
];

/// Which [`ARROW_KEYS`] are in `keys` and not bound to an action by
/// `bindings`, in `ARROW_KEYS` order.
pub fn free_arrows(keys: &KeySet, bindings: &Bindings) -> [bool; 4] {
    ARROW_KEYS.map(|k| keys.contains(k) && !bindings.binds_key(k))
}

/// Stick 2 on keyboard: the held arrow keys as `±1`, a diagonal
/// normalised to length 1. An arrow bound to an action doesn't count.
pub fn arrow_stick(frame: &ControllerFrame, bindings: &Bindings) -> Stick {
    digital_stick(free_arrows(&frame.keys_down, bindings))
}

/// Four held directions (left, right, up, down) as a stick: `±1` per
/// axis, opposites cancelling, a diagonal normalised to length 1.
fn digital_stick([left, right, up, down]: [bool; 4]) -> Stick {
    let axis = |neg: bool, pos: bool| f32::from(i8::from(pos) - i8::from(neg));
    let (x, y) = (axis(left, right), axis(up, down));
    if x != 0.0 && y != 0.0 {
        (
            x * std::f32::consts::FRAC_1_SQRT_2,
            y * std::f32::consts::FRAC_1_SQRT_2,
        )
    } else {
        (x, y)
    }
}

/// Returns the input source that holds any bound action this frame
/// and, for gamepad sources, the pad slot that holds it. Gamepad wins
/// ties since gamepads only emit deliberate input. If neither side holds
/// anything bound, `(prior, None)` is returned so a stray Esc or F-key
/// press can't flip the indicator. A held arrow key (stick 2 on
/// keyboard) counts as keyboard input.
///
/// The pad slot is what lets `mapping_for` pick the right family for
/// glyphs when controllers of different families are connected:
/// pressing X on a DualShock at slot 1 should label as "Cross"
/// regardless of what's at slot 0. `prev` carries the trigger history
/// [`resolve`] reads, so `L2`/`R2` count as held exactly when they fire.
pub fn detect_source(
    frame: &ControllerFrame,
    bindings: &Bindings,
    prev: &AnalogHistory,
    prior: InputSource,
) -> (InputSource, Option<i32>) {
    for (i, b) in BINDINGS.iter().enumerate() {
        let action = (i + 1) as u32;
        for (slot, pad) in frame.polled_pads() {
            // Buttons read through the same trigger rule as `resolve`,
            // so a trigger pull that fires no action can't flip the
            // source.
            let held = bindings
                .button(action, pad.family.unwrap_or_default())
                .is_some_and(|btn| pad_button_fires(pad, slot, prev, btn, Edge::Down))
                || b.axes
                    .iter()
                    .any(|(axis, sign)| axis_past(pad.axis(*axis), *sign));
            if held {
                return (InputSource::Gamepad, Some(slot));
            }
        }
    }
    if resolve_keys(frame, bindings).actions_down != 0 {
        return (InputSource::Keyboard, None);
    }
    // The arrows are stick 2 on keyboard, so aiming with them counts.
    if free_arrows(&frame.keys_down, bindings).contains(&true) {
        return (InputSource::Keyboard, None);
    }
    (prior, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{DefaultBindings, per_action};
    use crate::input::{
        ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_DOWN, ACTION_L1, ACTION_L2,
        ACTION_LEFT, ACTION_R1, ACTION_R2, ACTION_RIGHT, ACTION_SELECT, ACTION_UP, action_bit,
    };
    use crate::keymap::Keymap;
    use crate::pad_map::PadMap;
    use GamepadAxis::*;
    use GamepadButton::*;
    use KeyboardKey::*;

    fn bits(actions: &[u32]) -> u32 {
        actions.iter().fold(0, |m, a| m | action_bit(*a))
    }

    fn keys(held: &[KeyboardKey]) -> ControllerFrame {
        let mut f = ControllerFrame::default();
        for k in held {
            f.keys_down.insert(*k);
        }
        f
    }

    fn plugged(family: GamepadFamily) -> PadFrame {
        PadFrame {
            available: true,
            family: Some(family),
            ..PadFrame::default()
        }
    }

    /// A frame with one plugged-in pad at slot 0.
    fn pad(family: GamepadFamily) -> ControllerFrame {
        let mut f = ControllerFrame::default();
        f.pads[0] = plugged(family);
        f
    }

    fn hold(mut f: ControllerFrame, slot: usize, held: &[GamepadButton]) -> ControllerFrame {
        for b in held {
            f.pads[slot].buttons_down.insert(*b);
        }
        f
    }

    fn with_maps(f: &ControllerFrame, keymap: &Keymap, pad_map: &PadMap) -> ResolvedInput {
        resolve(
            f,
            &Bindings::remapped(keymap, pad_map),
            &AnalogHistory::new(),
        )
    }

    fn down(f: &ControllerFrame) -> u32 {
        with_maps(f, &Keymap::default(), &PadMap::default()).actions_down
    }

    fn resolve_sticks(
        f: &ControllerFrame,
        source: InputSource,
        pad: Option<i32>,
        held: u32,
    ) -> [Stick; 2] {
        resolve_analog(
            f,
            &Bindings::default(),
            &AnalogHistory::new(),
            source,
            pad,
            held,
        )
        .sticks
    }

    fn resolve_triggers(
        f: &ControllerFrame,
        prev: &AnalogHistory,
        source: InputSource,
        pad: Option<i32>,
        held: u32,
    ) -> [f32; 2] {
        resolve_analog(f, &Bindings::default(), prev, source, pad, held).triggers
    }

    #[test]
    fn each_action_has_exactly_one_default_key() {
        let defaults = [
            (ACTION_LEFT, KEY_A),
            (ACTION_RIGHT, KEY_D),
            (ACTION_UP, KEY_W),
            (ACTION_DOWN, KEY_S),
            (ACTION_BTN1, KEY_J),
            (ACTION_BTN2, KEY_K),
            (ACTION_BTN3, KEY_L),
            (ACTION_BTN4, KEY_SEMICOLON),
            (ACTION_L1, KEY_U),
            (ACTION_L2, KEY_SEVEN),
            (ACTION_R1, KEY_O),
            (ACTION_R2, KEY_NINE),
            (ACTION_SELECT, KEY_TAB),
        ];
        for (action, k) in defaults {
            assert_eq!(down(&keys(&[k])), bits(&[action]), "{k:?}");
        }
    }

    #[test]
    fn the_old_second_keys_fire_nothing() {
        for k in [
            KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN, KEY_Z, KEY_X, KEY_C, KEY_V, KEY_I, KEY_Q, KEY_E,
            KEY_ONE, KEY_THREE,
        ] {
            assert_eq!(down(&keys(&[k])), 0, "{k:?}");
        }
    }

    #[test]
    fn unbound_keys_fire_nothing() {
        assert_eq!(down(&keys(&[KEY_ESCAPE, KEY_ENTER, KEY_SPACE, KEY_F1])), 0);
    }

    #[test]
    fn dpad_fires_directions() {
        let dpad = [
            (ACTION_LEFT, GAMEPAD_BUTTON_LEFT_FACE_LEFT),
            (ACTION_RIGHT, GAMEPAD_BUTTON_LEFT_FACE_RIGHT),
            (ACTION_UP, GAMEPAD_BUTTON_LEFT_FACE_UP),
            (ACTION_DOWN, GAMEPAD_BUTTON_LEFT_FACE_DOWN),
        ];
        for (action, b) in dpad {
            let f = hold(pad(GamepadFamily::Xbox), 0, &[b]);
            assert_eq!(down(&f), bits(&[action]), "{b:?}");
        }
    }

    #[test]
    fn left_stick_fires_directions_past_the_deadzone_only() {
        let tilt = |axis: GamepadAxis, v: f32| {
            let mut f = pad(GamepadFamily::Xbox);
            f.pads[0].axes[axis as usize] = v;
            down(&f)
        };
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_X, -0.5), bits(&[ACTION_LEFT]));
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_X, 0.5), bits(&[ACTION_RIGHT]));
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_Y, -0.5), bits(&[ACTION_UP]));
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_Y, 0.5), bits(&[ACTION_DOWN]));
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_X, -0.3), 0, "on the deadzone edge");
        assert_eq!(tilt(GAMEPAD_AXIS_LEFT_Y, 0.2), 0);
        assert_eq!(tilt(GAMEPAD_AXIS_RIGHT_X, 1.0), 0, "right stick is unbound");
    }

    #[test]
    fn left_stick_edges_compare_against_last_frame() {
        let bindings = Bindings::default();
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_X as usize] = 0.8;
        let from_center = resolve(&f, &bindings, &AnalogHistory::with_left_stick(0, 0.0, 0.0));
        assert_eq!(from_center.actions_pressed, bits(&[ACTION_RIGHT]));
        let still_held = resolve(&f, &bindings, &AnalogHistory::with_left_stick(0, 0.9, 0.0));
        assert_eq!(still_held.actions_pressed, 0);
        assert_eq!(still_held.actions_down, bits(&[ACTION_RIGHT]));

        let centered = pad(GamepadFamily::Xbox);
        let let_go = resolve(
            &centered,
            &bindings,
            &AnalogHistory::with_left_stick(0, 0.0, -0.9),
        );
        assert_eq!(let_go.actions_released, bits(&[ACTION_UP]));
        assert_eq!(let_go.actions_down, 0);
    }

    #[test]
    fn each_default_pad_button_fires_exactly_one_action() {
        let cases = [
            (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, ACTION_BTN1),
            (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, ACTION_BTN2),
            (GAMEPAD_BUTTON_RIGHT_FACE_UP, ACTION_BTN3),
            (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, ACTION_BTN4),
            (GAMEPAD_BUTTON_LEFT_TRIGGER_1, ACTION_L1),
            (GAMEPAD_BUTTON_LEFT_TRIGGER_2, ACTION_L2),
            (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, ACTION_R1),
            (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, ACTION_R2),
            (GAMEPAD_BUTTON_MIDDLE_LEFT, ACTION_SELECT),
        ];
        for family in [GamepadFamily::Xbox, GamepadFamily::PlayStation] {
            for (b, action) in cases {
                let f = hold(pad(family), 0, &[b]);
                assert_eq!(down(&f), bits(&[action]), "{family:?} {b:?}");
            }
        }
    }

    #[test]
    fn start_guide_and_stick_clicks_fire_nothing() {
        for family in [
            GamepadFamily::Xbox,
            GamepadFamily::PlayStation,
            GamepadFamily::Nintendo,
        ] {
            let f = hold(
                pad(family),
                0,
                &[
                    GAMEPAD_BUTTON_MIDDLE_RIGHT,
                    GAMEPAD_BUTTON_MIDDLE,
                    GAMEPAD_BUTTON_LEFT_THUMB,
                    GAMEPAD_BUTTON_RIGHT_THUMB,
                ],
            );
            assert_eq!(down(&f), 0, "{family:?}");
        }
    }

    #[test]
    fn nintendo_pads_swap_south_and_east_for_btn1_and_btn2_only() {
        let cases = [
            (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, ACTION_BTN1),
            (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, ACTION_BTN2),
            // Everything else stays where it is on other families.
            (GAMEPAD_BUTTON_RIGHT_FACE_UP, ACTION_BTN3),
            (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, ACTION_BTN4),
            (GAMEPAD_BUTTON_LEFT_TRIGGER_1, ACTION_L1),
            (GAMEPAD_BUTTON_LEFT_TRIGGER_2, ACTION_L2),
            (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, ACTION_R1),
            (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, ACTION_R2),
            (GAMEPAD_BUTTON_MIDDLE_LEFT, ACTION_SELECT),
        ];
        for (b, action) in cases {
            let f = hold(pad(GamepadFamily::Nintendo), 0, &[b]);
            assert_eq!(down(&f), bits(&[action]), "{b:?}");
        }
    }

    #[test]
    fn each_pad_uses_its_own_family() {
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[1] = plugged(GamepadFamily::Nintendo);
        let f = hold(f, 1, &[GAMEPAD_BUTTON_RIGHT_FACE_RIGHT]);
        assert_eq!(down(&f), bits(&[ACTION_BTN1]));
    }

    #[test]
    fn a_pad_with_no_name_reads_as_xbox() {
        let mut f = hold(
            pad(GamepadFamily::Nintendo),
            0,
            &[GAMEPAD_BUTTON_RIGHT_FACE_DOWN],
        );
        f.pads[0].family = None;
        assert_eq!(down(&f), bits(&[ACTION_BTN1]));
    }

    #[test]
    fn keymap_override_replaces_the_keyboard_defaults() {
        let mut keymap = Keymap::default();
        keymap.overrides[(ACTION_LEFT - 1) as usize] = Some(KEY_Q);
        let pm = PadMap::default();
        let held = |f: &ControllerFrame| with_maps(f, &keymap, &pm).actions_down;
        assert_eq!(held(&keys(&[KEY_Q])), bits(&[ACTION_LEFT]));
        assert_eq!(held(&keys(&[KEY_LEFT])), 0);
        assert_eq!(held(&keys(&[KEY_A])), 0);
        // The gamepad side keeps its defaults.
        let f = hold(
            pad(GamepadFamily::Xbox),
            0,
            &[GAMEPAD_BUTTON_LEFT_FACE_LEFT],
        );
        assert_eq!(held(&f), bits(&[ACTION_LEFT]));
    }

    #[test]
    fn a_default_key_claimed_by_an_override_fires_only_its_new_owner() {
        let mut keymap = Keymap::default();
        keymap.overrides[(ACTION_BTN1 - 1) as usize] = Some(KEY_K);
        let pm = PadMap::default();
        assert_eq!(
            with_maps(&keys(&[KEY_K]), &keymap, &pm).actions_down,
            bits(&[ACTION_BTN1])
        );
        // BTN1's own default is gone, and BTN2 has no key left.
        assert_eq!(with_maps(&keys(&[KEY_J]), &keymap, &pm).actions_down, 0);
    }

    #[test]
    fn pad_map_override_replaces_the_gamepad_defaults() {
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_BTN1 as usize - 1] = Some(GAMEPAD_BUTTON_RIGHT_FACE_UP); // BTN1 -> north
        let km = Keymap::default();
        let held = |b| {
            let f = hold(pad(GamepadFamily::Xbox), 0, &[b]);
            with_maps(&f, &km, &pad_map).actions_down
        };
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_UP), bits(&[ACTION_BTN1]));
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_DOWN), 0);
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_LEFT), bits(&[ACTION_BTN4]));
        // The keyboard side keeps its defaults.
        assert_eq!(
            with_maps(&keys(&[KEY_J]), &km, &pad_map).actions_down,
            bits(&[ACTION_BTN1])
        );
    }

    #[test]
    fn pad_map_override_stops_the_nintendo_swap() {
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_BTN1 as usize - 1] = Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN); // BTN1 -> south
        let km = Keymap::default();
        let held = |b| {
            let f = hold(pad(GamepadFamily::Nintendo), 0, &[b]);
            with_maps(&f, &km, &pad_map).actions_down
        };
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_DOWN), bits(&[ACTION_BTN1]));
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT), 0);
    }

    #[test]
    fn remapped_new_actions_fire_from_their_new_key_and_button() {
        let mut keymap = Keymap::default();
        keymap.overrides[ACTION_L2 as usize - 1] = Some(KEY_SPACE);
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_SELECT as usize - 1] = Some(GAMEPAD_BUTTON_RIGHT_TRIGGER_2);
        let r = with_maps(&keys(&[KEY_SPACE]), &keymap, &pad_map);
        assert_eq!(r.actions_down, bits(&[ACTION_L2]));
        let f = hold(
            pad(GamepadFamily::Xbox),
            0,
            &[GAMEPAD_BUTTON_RIGHT_TRIGGER_2],
        );
        assert_eq!(
            with_maps(&f, &keymap, &pad_map).actions_down,
            bits(&[ACTION_SELECT]),
            "RT now fires SELECT only: R2 lost it to the override"
        );
    }

    #[test]
    fn a_pad_override_on_a_direction_moves_its_button_but_keeps_the_stick() {
        // LEFT and BTN4 swap places on the pad: west fires LEFT, the
        // d-pad's left fires BTN4, and the stick still steers.
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_LEFT as usize - 1] = Some(GAMEPAD_BUTTON_RIGHT_FACE_LEFT);
        pad_map.overrides[ACTION_BTN4 as usize - 1] = Some(GAMEPAD_BUTTON_LEFT_FACE_LEFT);
        let km = Keymap::default();
        let held = |b| {
            let f = hold(pad(GamepadFamily::Xbox), 0, &[b]);
            with_maps(&f, &km, &pad_map).actions_down
        };
        assert_eq!(held(GAMEPAD_BUTTON_RIGHT_FACE_LEFT), bits(&[ACTION_LEFT]));
        assert_eq!(held(GAMEPAD_BUTTON_LEFT_FACE_LEFT), bits(&[ACTION_BTN4]));

        let mut f = pad(GamepadFamily::Xbox);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_X as usize] = -0.9;
        assert_eq!(
            with_maps(&f, &km, &pad_map).actions_down,
            bits(&[ACTION_LEFT])
        );
        assert_eq!(
            detect_source(
                &f,
                &Bindings::remapped(&km, &pad_map),
                &AnalogHistory::new(),
                InputSource::Keyboard
            ),
            (InputSource::Gamepad, Some(0))
        );
    }

    #[test]
    fn key_and_button_edges_resolve_to_pressed_and_released() {
        let mut f = pad(GamepadFamily::Xbox);
        f.keys_pressed.insert(KEY_J);
        f.keys_released.insert(KEY_K);
        f.pads[0]
            .buttons_pressed
            .insert(GAMEPAD_BUTTON_LEFT_FACE_UP);
        f.pads[0]
            .buttons_released
            .insert(GAMEPAD_BUTTON_RIGHT_FACE_UP);
        let r = with_maps(&f, &Keymap::default(), &PadMap::default());
        assert_eq!(r.actions_down, 0);
        assert_eq!(r.actions_pressed, bits(&[ACTION_BTN1, ACTION_UP]));
        assert_eq!(r.actions_released, bits(&[ACTION_BTN2, ACTION_BTN3]));
    }

    #[test]
    fn pads_are_ignored_while_unfocused_or_unplugged() {
        let south = |f| hold(f, 0, &[GAMEPAD_BUTTON_RIGHT_FACE_DOWN]);
        let mut f = south(pad(GamepadFamily::Xbox));
        f.keys_down.insert(KEY_A);
        f.focused = false;
        assert_eq!(down(&f), bits(&[ACTION_LEFT]), "keyboard still works");
        let mut f = south(pad(GamepadFamily::Xbox));
        f.pads[0].available = false;
        assert_eq!(down(&f), 0);
    }

    #[test]
    fn resolved_input_reads_actions_by_id() {
        let r = with_maps(&keys(&[KEY_L]), &Keymap::default(), &PadMap::default());
        assert!(r.down(ACTION_BTN3));
        assert!(!r.down(ACTION_BTN1));
        assert!(!r.down(0));
        assert!(!r.down(99));
    }

    #[test]
    fn detect_source_prefers_the_gamepad_and_names_its_slot() {
        let bindings = Bindings::default();
        let mut f = ControllerFrame::default();
        f.pads[2] = plugged(GamepadFamily::PlayStation);
        let mut f = hold(f, 2, &[GAMEPAD_BUTTON_RIGHT_FACE_DOWN]);
        f.keys_down.insert(KEY_J);
        assert_eq!(
            detect_source(&f, &bindings, &AnalogHistory::new(), InputSource::Keyboard),
            (InputSource::Gamepad, Some(2))
        );
        assert_eq!(
            detect_source(
                &keys(&[KEY_J]),
                &bindings,
                &AnalogHistory::new(),
                InputSource::Gamepad
            ),
            (InputSource::Keyboard, None)
        );
    }

    #[test]
    fn a_remapped_nintendo_pad_is_the_source_when_its_button_fires() {
        let mut pad_map = PadMap::default();
        pad_map.overrides[ACTION_BTN1 as usize - 1] = Some(GAMEPAD_BUTTON_RIGHT_FACE_UP);
        let bindings = Bindings::remapped(&Keymap::default(), &pad_map);
        // BTN2 is on south there, though its button elsewhere is east.
        let f = hold(
            pad(GamepadFamily::Nintendo),
            0,
            &[GAMEPAD_BUTTON_RIGHT_FACE_DOWN],
        );
        let none = AnalogHistory::new();
        assert_eq!(
            resolve(&f, &bindings, &none).actions_down,
            bits(&[ACTION_BTN2])
        );
        assert_eq!(
            detect_source(&f, &bindings, &none, InputSource::Keyboard),
            (InputSource::Gamepad, Some(0))
        );
    }

    #[test]
    fn an_arrow_key_switches_the_source_to_the_keyboard() {
        let bindings = Bindings::default();
        let none = AnalogHistory::new();
        for k in [KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN] {
            assert_eq!(
                detect_source(&keys(&[k]), &bindings, &none, InputSource::Gamepad),
                (InputSource::Keyboard, None),
                "{k:?}"
            );
        }
    }

    #[test]
    fn detect_source_keeps_the_prior_source_for_unbound_input() {
        let bindings = Bindings::default();
        let f = keys(&[KEY_ESCAPE, KEY_F1]);
        assert_eq!(
            detect_source(&f, &bindings, &AnalogHistory::new(), InputSource::Gamepad),
            (InputSource::Gamepad, None)
        );
    }

    #[test]
    fn a_trigger_flips_the_source_exactly_when_it_fires_its_action() {
        let bindings = Bindings::default();
        let live = AnalogHistory::with_triggers(0, [0.0; 2]);
        let fresh = AnalogHistory::new();
        // (left pull, button held, history, fires L2)
        let cases = [
            (0.0, false, &live, false),
            (0.3, false, &live, false),
            (0.49, false, &live, false),
            // Past the engine's threshold but short of raylib's own
            // button point (0.55 on desktop): fires, so it's a pad.
            (0.52, false, &live, true),
            (0.8, true, &live, true),
            // An unreported axis reads its button.
            (0.5, false, &fresh, false),
            (0.5, true, &fresh, true),
        ];
        for (pull, button, prev, fires) in cases {
            let mut f = triggers_pulled(pull, 0.0);
            if !prev.trigger_live(0, 0) {
                f.pads[0].axes[GAMEPAD_AXIS_LEFT_TRIGGER as usize] = 0.0;
            }
            if button {
                f = hold(f, 0, &[GAMEPAD_BUTTON_LEFT_TRIGGER_2]);
            }
            let resolved = resolve(&f, &bindings, prev);
            assert_eq!(resolved.down(ACTION_L2), fires, "{pull} {button}");
            let expected = if fires {
                (InputSource::Gamepad, Some(0))
            } else {
                (InputSource::Keyboard, None)
            };
            assert_eq!(
                detect_source(&f, &bindings, prev, InputSource::Keyboard),
                expected,
                "{pull} {button}"
            );
        }
    }

    #[test]
    fn capture_takes_a_trigger_the_frame_it_fires() {
        let any = [
            GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
            GAMEPAD_BUTTON_LEFT_TRIGGER_2,
        ];
        let capture = |pull, was| {
            first_pressed_button(
                &triggers_pulled(pull, 0.0),
                &AnalogHistory::with_triggers(0, [was, 0.0]),
                &any,
            )
        };
        assert_eq!(capture(0.52, 0.0), Some(GAMEPAD_BUTTON_LEFT_TRIGGER_2));
        assert_eq!(capture(0.3, 0.0), None, "a light pull binds nothing");
        assert_eq!(capture(0.9, 0.7), None, "already held last frame");
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[0]
            .buttons_pressed
            .insert(GAMEPAD_BUTTON_RIGHT_FACE_DOWN);
        assert_eq!(
            first_pressed_button(&f, &AnalogHistory::new(), &any),
            Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
        f.focused = false;
        assert_eq!(first_pressed_button(&f, &AnalogHistory::new(), &any), None);
    }

    /// A frame with one Xbox pad at slot 0 whose left stick reads `x, y`
    /// and right stick reads `rx, ry`, resolved with that pad as the
    /// last source.
    fn pad_sticks(x: f32, y: f32, rx: f32, ry: f32) -> [(f32, f32); 2] {
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_X as usize] = x;
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_Y as usize] = y;
        f.pads[0].axes[GAMEPAD_AXIS_RIGHT_X as usize] = rx;
        f.pads[0].axes[GAMEPAD_AXIS_RIGHT_Y as usize] = ry;
        let actions = down(&f);
        resolve_sticks(&f, InputSource::Gamepad, Some(0), actions)
    }

    #[test]
    fn a_resting_stick_reads_exactly_zero() {
        assert_eq!(pad_sticks(0.0, 0.0, 0.0, 0.0), [(0.0, 0.0); 2]);
        // Drift inside the deadzone is swallowed on both sticks.
        assert_eq!(pad_sticks(0.2, -0.1, -0.25, 0.05), [(0.0, 0.0); 2]);
        assert_eq!(pad_sticks(0.3, 0.0, 0.0, -0.3), [(0.0, 0.0); 2]);
    }

    fn magnitude((x, y): (f32, f32)) -> f32 {
        x.hypot(y)
    }

    #[test]
    fn a_tilt_just_past_the_deadzone_starts_near_zero() {
        let [left, right] = pad_sticks(0.31, 0.0, 0.0, -0.31);
        assert!(left.0 > 0.0 && left.0 < 0.02, "{left:?}");
        assert_eq!(left.1, 0.0);
        assert!(right.1 < 0.0 && right.1 > -0.02, "{right:?}");
        assert_eq!(right.0, 0.0);
        // Radial, not per axis: a diagonal past the deadzone moves both
        // axes even though neither alone is past 0.3.
        let [diag, _] = pad_sticks(0.25, 0.25, 0.0, 0.0);
        assert!(diag.0 > 0.0 && diag.1 > 0.0, "{diag:?}");
    }

    #[test]
    fn full_tilt_reads_magnitude_one() {
        let [left, right] = pad_sticks(-1.0, 0.0, 0.0, 1.0);
        assert_eq!(left, (-1.0, 0.0));
        assert_eq!(right, (0.0, 1.0));
        // A square-gated pad reaching both corners still caps at 1.
        let [corner, _] = pad_sticks(1.0, 1.0, 0.0, 0.0);
        assert!((magnitude(corner) - 1.0).abs() < 1e-6, "{corner:?}");
        assert!((corner.0 - corner.1).abs() < 1e-6, "keeps its heading");
    }

    #[test]
    fn the_rescaled_response_rises_monotonically() {
        let mut last = 0.0;
        for step in 0..=100 {
            let v = step as f32 / 100.0;
            let m = magnitude(pad_sticks(v, 0.0, 0.0, 0.0)[0]);
            assert!(m >= last, "dropped at {v}: {m} < {last}");
            assert!(m <= 1.0);
            last = m;
        }
        assert_eq!(last, 1.0);
        assert!(
            magnitude(pad_sticks(0.4, 0.0, 0.0, 0.0)[0])
                < magnitude(pad_sticks(0.6, 0.0, 0.0, 0.0)[0])
        );
    }

    fn keyboard_sticks(held: &[KeyboardKey]) -> [(f32, f32); 2] {
        let f = keys(held);
        resolve_sticks(&f, InputSource::Keyboard, None, down(&f))
    }

    #[test]
    fn the_keyboard_fallback_reads_directions_on_stick_one() {
        assert_eq!(keyboard_sticks(&[]), [(0.0, 0.0); 2]);
        assert_eq!(keyboard_sticks(&[KEY_A])[0], (-1.0, 0.0));
        assert_eq!(keyboard_sticks(&[KEY_D])[0], (1.0, 0.0));
        assert_eq!(keyboard_sticks(&[KEY_W])[0], (0.0, -1.0));
        assert_eq!(keyboard_sticks(&[KEY_S])[0], (0.0, 1.0));
        assert_eq!(keyboard_sticks(&[KEY_A, KEY_D])[0], (0.0, 0.0));
        for held in [[KEY_W, KEY_D], [KEY_S, KEY_A]] {
            let [s1, s2] = keyboard_sticks(&held);
            assert!((magnitude(s1) - 1.0).abs() < 1e-6, "{held:?}: {s1:?}");
            assert!((s1.0.abs() - s1.1.abs()).abs() < 1e-6, "{s1:?}");
            assert_eq!(s2, (0.0, 0.0), "stick 2 rests on the keyboard");
        }
        let [ur, _] = keyboard_sticks(&[KEY_W, KEY_D]);
        assert!(ur.0 > 0.0 && ur.1 < 0.0);
    }

    #[test]
    fn the_arrow_keys_drive_stick_two_on_the_keyboard() {
        assert_eq!(down(&keys(&[KEY_LEFT, KEY_UP])), 0, "arrows fire no action");
        assert_eq!(keyboard_sticks(&[KEY_LEFT]), [(0.0, 0.0), (-1.0, 0.0)]);
        assert_eq!(keyboard_sticks(&[KEY_RIGHT])[1], (1.0, 0.0));
        assert_eq!(keyboard_sticks(&[KEY_UP])[1], (0.0, -1.0));
        assert_eq!(keyboard_sticks(&[KEY_DOWN])[1], (0.0, 1.0));
        assert_eq!(keyboard_sticks(&[KEY_LEFT, KEY_RIGHT])[1], (0.0, 0.0));
        let [s1, s2] = keyboard_sticks(&[KEY_UP, KEY_RIGHT, KEY_A]);
        assert_eq!(s1, (-1.0, 0.0), "WASD keeps stick 1");
        assert!((magnitude(s2) - 1.0).abs() < 1e-6, "{s2:?}");
        assert!(
            s2.0 > 0.0 && s2.1 < 0.0 && (s2.0 + s2.1).abs() < 1e-6,
            "{s2:?}"
        );
    }

    #[test]
    fn an_arrow_bound_to_an_action_stops_feeding_stick_two() {
        let mut keymap = Keymap::default();
        keymap.overrides[ACTION_BTN1 as usize - 1] = Some(KEY_LEFT);
        let f = keys(&[KEY_LEFT, KEY_UP]);
        let held = with_maps(&f, &keymap, &PadMap::default()).actions_down;
        assert_eq!(held, bits(&[ACTION_BTN1]));
        let analog = resolve_analog(
            &f,
            &Bindings::remapped(&keymap, &PadMap::default()),
            &AnalogHistory::new(),
            InputSource::Keyboard,
            None,
            held,
        );
        assert_eq!(analog.sticks[1], (0.0, -1.0), "only Up still aims");
    }

    #[test]
    fn a_pad_source_reads_its_right_stick_not_the_arrows() {
        let mut f = pad(GamepadFamily::Xbox);
        f.keys_down.insert(KEY_LEFT);
        assert_eq!(
            resolve_sticks(&f, InputSource::Gamepad, Some(0), 0)[1],
            (0.0, 0.0)
        );
    }

    #[test]
    fn the_fallback_reads_directions_from_any_source_but_a_pad() {
        // Touch-overlay direction bits arrive as action bits too.
        let f = ControllerFrame::default();
        let held = bits(&[ACTION_DOWN]);
        assert_eq!(
            resolve_sticks(&f, InputSource::Keyboard, None, held),
            [(0.0, 1.0), (0.0, 0.0)]
        );
        assert_eq!(direction_stick(held), (0.0, 1.0));
    }

    #[test]
    fn sticks_read_the_most_recently_active_pad() {
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[1] = plugged(GamepadFamily::PlayStation);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_X as usize] = -1.0;
        f.pads[1].axes[GAMEPAD_AXIS_RIGHT_Y as usize] = 1.0;
        let [l, r] = resolve_sticks(&f, InputSource::Gamepad, Some(1), 0);
        assert_eq!((l, r), ((0.0, 0.0), (0.0, 1.0)));
        // An unplugged or unfocused last pad reads rest.
        f.pads[1].available = false;
        assert_eq!(
            resolve_sticks(&f, InputSource::Gamepad, Some(1), 0),
            [(0.0, 0.0); 2]
        );
        f.focused = false;
        assert_eq!(
            resolve_sticks(&f, InputSource::Gamepad, Some(0), 0),
            [(0.0, 0.0); 2]
        );
    }

    /// A frame with one Xbox pad at slot 0 whose analog triggers read
    /// `l, r` in `0..1` (raylib reports `-1..1`).
    fn triggers_pulled(l: f32, r: f32) -> ControllerFrame {
        let mut f = pad(GamepadFamily::Xbox);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_TRIGGER as usize] = l * 2.0 - 1.0;
        f.pads[0].axes[GAMEPAD_AXIS_RIGHT_TRIGGER as usize] = r * 2.0 - 1.0;
        f
    }

    /// Resolves `f` with slot 0's trigger axes already live, as an
    /// analog pad's are after its first frame at rest.
    fn resolve_live(f: &ControllerFrame, prev: [f32; 2]) -> ResolvedInput {
        let tracker = AnalogHistory::with_triggers(0, prev);
        resolve(f, &Bindings::default(), &tracker)
    }

    #[test]
    fn a_trigger_fires_its_action_from_half_pulled() {
        let held = |l, r| resolve_live(&triggers_pulled(l, r), [0.0; 2]).actions_down;
        assert_eq!(held(0.5, 0.0), bits(&[ACTION_L2]));
        assert_eq!(held(0.0, 0.5), bits(&[ACTION_R2]));
        assert_eq!(held(1.0, 1.0), bits(&[ACTION_L2, ACTION_R2]));
        assert_eq!(held(0.49, 0.49), 0);
        assert_eq!(held(0.0, 0.0), 0, "a released trigger fires nothing");
    }

    #[test]
    fn trigger_edges_compare_against_last_frame() {
        let crossing = resolve_live(&triggers_pulled(0.6, 0.0), [0.4, 0.0]);
        assert_eq!(crossing.actions_pressed, bits(&[ACTION_L2]));
        let still = resolve_live(&triggers_pulled(0.6, 0.0), [0.9, 0.0]);
        assert_eq!(still.actions_pressed, 0);
        assert_eq!(still.actions_down, bits(&[ACTION_L2]));
        let let_go = resolve_live(&triggers_pulled(0.0, 0.3), [0.0, 0.7]);
        assert_eq!(let_go.actions_released, bits(&[ACTION_R2]));
        assert_eq!(let_go.actions_down, 0);
    }

    fn pad_triggers(f: &ControllerFrame, prev: &AnalogHistory) -> [f32; 2] {
        resolve_triggers(f, prev, InputSource::Gamepad, Some(0), 0)
    }

    #[test]
    fn an_analog_trigger_reads_its_pull() {
        let live = AnalogHistory::with_triggers(0, [0.0; 2]);
        assert_eq!(pad_triggers(&triggers_pulled(0.0, 1.0), &live), [0.0, 1.0]);
        assert_eq!(
            pad_triggers(&triggers_pulled(0.25, 0.5), &live),
            [0.25, 0.5]
        );
        // A trigger resting at -1 is live from its first frame.
        assert_eq!(
            pad_triggers(&triggers_pulled(0.0, 0.75), &AnalogHistory::new()),
            [0.0, 0.75]
        );
    }

    #[test]
    fn a_digital_trigger_reads_zero_or_one() {
        // GLFW maps a button-only trigger onto the axis as -1 or 1.
        let live = AnalogHistory::with_triggers(0, [0.0; 2]);
        assert_eq!(pad_triggers(&triggers_pulled(1.0, 0.0), &live), [1.0, 0.0]);
        // Android leaves the axis at rest and reports the button.
        let f = hold(
            triggers_pulled(0.0, 0.0),
            0,
            &[GAMEPAD_BUTTON_RIGHT_TRIGGER_2],
        );
        assert_eq!(pad_triggers(&f, &live), [0.0, 1.0]);
        assert_eq!(down(&f), bits(&[ACTION_R2]));
    }

    #[test]
    fn an_unreported_trigger_axis_reads_its_button() {
        // The web never writes the trigger axes: raylib reads 0.0, which
        // must not count as a half pull.
        let f = pad(GamepadFamily::Xbox);
        let fresh = AnalogHistory::new();
        assert_eq!(pad_triggers(&f, &fresh), [0.0, 0.0]);
        assert_eq!(resolve(&f, &Bindings::default(), &fresh).actions_down, 0);
        let f = hold(f, 0, &[GAMEPAD_BUTTON_LEFT_TRIGGER_2]);
        assert_eq!(pad_triggers(&f, &fresh), [1.0, 0.0]);
        assert_eq!(down(&f), bits(&[ACTION_L2]));
    }

    #[test]
    fn the_keyboard_fallback_reads_one_while_the_action_is_held() {
        let f = keys(&[KEY_SEVEN]);
        let fallback =
            |held| resolve_triggers(&f, &AnalogHistory::new(), InputSource::Keyboard, None, held);
        assert_eq!(fallback(down(&f)), [1.0, 0.0]);
        assert_eq!(fallback(bits(&[ACTION_R2])), [0.0, 1.0], "touch bits too");
        assert_eq!(fallback(bits(&[ACTION_L1, ACTION_R1])), [0.0, 0.0]);
    }

    #[test]
    fn triggers_read_the_most_recently_active_pad() {
        let mut f = triggers_pulled(1.0, 0.0);
        f.pads[1] = plugged(GamepadFamily::PlayStation);
        f.pads[1].axes[GAMEPAD_AXIS_RIGHT_TRIGGER as usize] = 1.0;
        let t = AnalogHistory::new();
        assert_eq!(
            resolve_triggers(&f, &t, InputSource::Gamepad, Some(1), 0),
            [0.0, 1.0]
        );
        f.focused = false;
        assert_eq!(
            resolve_triggers(&f, &t, InputSource::Gamepad, Some(0), 0),
            [0.0, 0.0]
        );
    }

    #[test]
    fn recorded_history_carries_sticks_and_triggers_into_the_next_frame() {
        let bindings = Bindings::default();
        let mut f = triggers_pulled(0.0, 0.8);
        f.pads[0].axes[GAMEPAD_AXIS_LEFT_X as usize] = -0.9;
        let mut history = AnalogHistory::new();
        let first = resolve(&f, &bindings, &history);
        assert_eq!(first.actions_pressed, bits(&[ACTION_LEFT, ACTION_R2]));
        history.record(&f);
        let held = resolve(&f, &bindings, &history);
        assert_eq!(held.actions_pressed, 0, "no fresh press while held");
        assert_eq!(held.actions_down, bits(&[ACTION_LEFT, ACTION_R2]));
        // The left trigger rested at -1, so it is live: a later exact
        // 0.0 is a real half pull, not an unreported axis.
        let half = triggers_pulled(0.5, 0.0);
        assert_eq!(
            resolve_triggers(&half, &history, InputSource::Gamepad, Some(0), 0),
            [0.5, 0.0]
        );
        // Unplugging forgets the pad.
        let mut gone = f;
        gone.pads[0].available = false;
        history.record(&gone);
        assert_eq!(history, AnalogHistory::new());
    }

    #[test]
    fn active_family_is_the_lowest_plugged_in_named_pad() {
        let mut f = ControllerFrame::default();
        assert_eq!(f.active_family(), GamepadFamily::Xbox);
        f.pads[0].family = Some(GamepadFamily::Nintendo); // named but unplugged
        f.pads[1] = plugged(GamepadFamily::PlayStation);
        assert_eq!(f.active_family(), GamepadFamily::PlayStation);
        assert_eq!(f.pad_family(0), GamepadFamily::Nintendo);
        assert_eq!(f.pad_family(3), GamepadFamily::Xbox);
    }

    /// The bindings of a game with these defaults and a player who
    /// remapped nothing.
    fn game_bindings(keys: &[(u32, KeyboardKey)], buttons: &[(u32, GamepadButton)]) -> Bindings {
        let game = DefaultBindings {
            keys: per_action(keys),
            buttons: per_action(buttons),
        };
        Bindings::resolve(&game, &Keymap::default(), &PadMap::default())
    }

    #[test]
    fn an_arrow_in_the_games_defaults_fires_its_action_and_not_stick_two() {
        let bindings = game_bindings(&[(ACTION_BTN1, KEY_LEFT)], &[]);
        let f = keys(&[KEY_LEFT, KEY_UP]);
        assert_eq!(
            resolve_keys(&f, &bindings).actions_down,
            bits(&[ACTION_BTN1])
        );
        assert_eq!(arrow_stick(&f, &bindings), (0.0, -1.0), "only Up aims");
        assert_eq!(
            free_arrows(&f.keys_down, &bindings),
            [false, false, true, false],
            "nor does it move through the pause menu"
        );
    }

    /// Each case holds one button of a Nintendo gamepad: it flips the
    /// source exactly when it fires an action.
    #[test]
    fn a_nintendo_pad_with_game_defaults_is_the_source_when_it_fires() {
        let bindings = game_bindings(&[], &[(ACTION_BTN1, GAMEPAD_BUTTON_RIGHT_FACE_UP)]);
        for (held, action) in [
            (GAMEPAD_BUTTON_RIGHT_FACE_UP, Some(ACTION_BTN1)),
            (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, Some(ACTION_BTN2)),
            (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, None),
        ] {
            let f = hold(pad(GamepadFamily::Nintendo), 0, &[held]);
            let none = AnalogHistory::new();
            assert_eq!(
                resolve(&f, &bindings, &none).actions_down,
                action.map_or(0, action_bit),
                "{held:?}"
            );
            let source = detect_source(&f, &bindings, &none, InputSource::Keyboard).0;
            assert_eq!(source == InputSource::Gamepad, action.is_some(), "{held:?}");
        }
    }
}

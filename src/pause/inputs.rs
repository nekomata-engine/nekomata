//! Input bundles for the pause menu.
//!
//! `MenuInputs` is the per-frame snapshot of the navigation actions
//! (up/down/left/right/btn1/btn2/toggle). `KeyConfigInputs` is the raw
//! key state the Key Config flow consumes (one captured key plus the
//! delete/backspace gestures).
//!
//! Splitting them out lets the parent `update_with` stay a pure
//! transition that takes already-bundled inputs, which is what makes
//! the integration tests in `pause.rs` cheap to write — they
//! construct these structs directly without any raylib handle.

use crate::bindings::{Bindings, LayeredBindings};
use crate::controller::{self, AnalogHistory, ControllerFrame};
use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_COUNT, ACTION_DOWN, ACTION_LEFT, ACTION_RIGHT, ACTION_UP,
    action_bit, polled_gamepad_slots,
};
use crate::keymap::Keymap;
use crate::pad_map::{self, PadMap};
use crate::touch::TouchFrame;
use crate::touch_overlay::OverlayPresses;
use sola_raylib::prelude::*;

/// Per-frame navigation inputs for the menu. `toggle` (Esc / P /
/// gamepad Start) is the open/close key and is shared across every
/// view to consistently mean "go up one level." Enter is asymmetric:
/// it opens the menu like a toggle when closed, but inside the menu
/// it folds into `btn1` so it picks the highlighted option instead
/// of dismissing.
#[derive(Default, Clone, Copy)]
pub(super) struct MenuInputs {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub btn1: bool,
    pub btn2: bool,
    pub toggle: bool,
    /// True iff the gamepad Start button fired this frame. Also feeds
    /// into `toggle`; tracked separately so views that want a
    /// gamepad-specific Start behavior (Pad Config's reset gesture)
    /// can claim the press before the central toggle dispatcher does.
    pub start_press: bool,
    /// True iff Backspace was pressed this frame. Backs out one level
    /// like Esc (Esc is swallowed by web fullscreen), except in the
    /// capture views, where it undoes the last binding instead.
    pub backspace: bool,
    /// True iff Android's Back button or gesture was used this frame. It
    /// opens the menu and backs out one level, like Esc, in every view.
    pub system_back: bool,
    /// Height in game pixels where a finger landed this frame, off the
    /// touch overlay's buttons. `PauseMenu::pick_tapped_row` turns it
    /// into a choice of the row there.
    pub tap_y: Option<f32>,
}

impl MenuInputs {
    /// True if a key or a gamepad button was pressed this frame.
    pub(super) fn any(&self) -> bool {
        let Self {
            up,
            down,
            left,
            right,
            btn1,
            btn2,
            toggle,
            start_press,
            backspace,
            // Neither says that the player has keys or a gamepad.
            system_back: _,
            tap_y: _,
        } = *self;
        up || down || left || right || btn1 || btn2 || toggle || start_press || backspace
    }

    /// Folds this frame's touch overlay presses in: the pause button
    /// is the toggle, and the d-pad and BTN1/BTN2 navigate like their
    /// keys. Overlay buttons aren't remappable, so this sits beside
    /// the keymap rather than going through it.
    pub(super) fn with_overlay(self, overlay: &OverlayPresses) -> Self {
        let pressed = |a: u32| overlay.pressed & action_bit(a) != 0;
        Self {
            up: self.up || pressed(ACTION_UP),
            down: self.down || pressed(ACTION_DOWN),
            left: self.left || pressed(ACTION_LEFT),
            right: self.right || pressed(ACTION_RIGHT),
            btn1: self.btn1 || pressed(ACTION_BTN1),
            btn2: self.btn2 || pressed(ACTION_BTN2),
            toggle: self.toggle || overlay.pause_pressed,
            ..self
        }
    }
}

/// What fingers did this frame, for the menu to read.
#[derive(Copy, Clone)]
pub struct TouchPresses<'a> {
    pub overlay: &'a OverlayPresses,
    /// See [`tap_y`].
    pub tap_y: Option<f32>,
}

/// Height of the first finger that landed this frame, in the units of
/// `touches`, leaving out the fingers that the touch overlay `owned`.
pub fn tap_y(touches: &TouchFrame, owned: u8) -> Option<f32> {
    touches.iter().enumerate().find_map(|(i, p)| {
        p.filter(|p| p.pressed && owned & (1 << i) == 0)
            .map(|p| p.pos.1)
    })
}

/// The keys pressed this frame, as raylib's key codes. raylib clears its
/// queue of them every frame, and nothing else in a running game reads it.
pub(super) struct QueuedKeys(Vec<u32>);

impl QueuedKeys {
    pub(super) fn take(rl: &mut RaylibHandle) -> Self {
        Self(std::iter::from_fn(|| rl.get_key_pressed_number()).collect())
    }

    /// Whether Android's Back is among them. Only the queue tells:
    /// Android sends the Back gesture's press and release together, which
    /// `is_key_pressed` never sees, and sola-raylib's `get_key_pressed`
    /// doesn't know the key.
    pub(super) fn has_system_back(&self) -> bool {
        self.0.contains(&(KeyboardKey::KEY_BACK as u32))
    }

    /// The keys sola-raylib knows, oldest press first.
    pub(super) fn keys(&self) -> impl Iterator<Item = KeyboardKey> {
        self.0.iter().filter_map(|&code| key_from_i32(code as i32))
    }
}

/// Raw key state for the Key Config capture/undo gestures. Bundled to
/// keep `update_with`'s arity reasonable.
#[derive(Default, Clone, Copy)]
pub(super) struct KeyConfigInputs {
    pub captured_key: Option<KeyboardKey>,
    pub delete: bool,
    pub backspace: bool,
}

/// Raw gamepad state for the Pad Config capture/undo gestures. Mirror
/// of `KeyConfigInputs`. `delete` is read off the keyboard (gamepad
/// Start resets, see `PauseMenu::update_with`); `undo` is Backspace or
/// a stick click, see [`pad_config_inputs`].
#[derive(Default, Clone, Copy)]
pub(super) struct PadConfigInputs {
    pub captured_button: Option<GamepadButton>,
    pub delete: bool,
    pub undo: bool,
}

/// The pad buttons that undo the last Pad Config capture: the stick
/// clicks. They are reserved (never in `pad_map::BINDABLE_BUTTONS`), so
/// a pad-only player can always step back.
const PAD_UNDO_BUTTONS: [GamepadButton; 2] = [
    GamepadButton::GAMEPAD_BUTTON_LEFT_THUMB,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_THUMB,
];

/// Pad Config's inputs for one frame: the first bindable button pressed
/// on any polled pad (triggers at the threshold that fires `L2`/`R2`),
/// and undo from Backspace or a stick click. `delete` and `backspace`
/// are this frame's keyboard presses.
pub(super) fn pad_config_inputs(
    frame: &ControllerFrame,
    history: &AnalogHistory,
    delete: bool,
    backspace: bool,
) -> PadConfigInputs {
    PadConfigInputs {
        captured_button: controller::first_pressed_button(
            frame,
            history,
            pad_map::BINDABLE_BUTTONS,
        ),
        delete,
        undo: backspace
            || controller::first_pressed_button(frame, history, &PAD_UNDO_BUTTONS).is_some(),
    }
}

/// Capture-mode raw inputs grouped together. Both Key Config and Pad
/// Config feed their state in alongside the navigation inputs, so the
/// pure `update_with` transition takes one bundle instead of a tail of
/// positional args.
#[derive(Default, Clone, Copy)]
pub(super) struct CaptureInputs {
    pub kc: KeyConfigInputs,
    pub pc: PadConfigInputs,
}

/// The player's remaps, which the capture screens start from, and the
/// bindings in force, which everything else in the menu reads. Public so
/// the session can construct one to pass into `PauseMenu::update` /
/// `::draw`.
#[derive(Copy, Clone)]
pub struct Maps<'a> {
    pub keymap: &'a Keymap,
    pub pad_map: &'a PadMap,
    pub bindings: Bindings,
}

impl<'a> Maps<'a> {
    pub fn of(bindings: &'a LayeredBindings) -> Self {
        Self {
            keymap: bindings.keymap(),
            pad_map: bindings.pad_map(),
            bindings: *bindings.resolved(),
        }
    }

    /// Test-only maps of a player with these remaps.
    #[cfg(test)]
    pub fn new(keymap: &'a Keymap, pad_map: &'a PadMap) -> Self {
        Self {
            keymap,
            pad_map,
            bindings: Bindings::remapped(keymap, pad_map),
        }
    }
}

/// Read-only per-frame state the pause menu needs from the session.
/// Bundles `settings`, the remaps and bindings, and the snapshot of
/// `neko.menu_item` labels so `update` / `draw` don't grow a long
/// tail of positional args (clippy flags 7+, and bundling these is
/// the cleaner fix than a `#[allow]`).
#[derive(Copy, Clone)]
pub struct PauseFrame<'a> {
    pub settings: &'a crate::settings::Settings,
    pub maps: Maps<'a>,
    pub menu_items: &'a [String],
    /// The screen the menu is laid out on.
    pub screen: crate::ui_scale::UiScreen,
}

/// Reads the navigation inputs once per frame. Face buttons are
/// per-pad family-aware inside `controller::resolve`, so this works
/// correctly when multiple controllers of different families are
/// connected. Stick and trigger edges compare against `history`.
///
/// `pause_open` routes Enter asymmetrically: when closed, Enter is a
/// toggle (opens the menu); when open, Enter folds into `btn1`
/// (selects the highlighted option) so a stray Enter doesn't dismiss
/// the menu without confirming. Alt+Enter is reserved for fullscreen
/// in either state.
pub(super) fn read_inputs(
    rl: &RaylibHandle,
    controls: &ControllerFrame,
    bindings: &Bindings,
    history: &AnalogHistory,
    pause_open: bool,
) -> MenuInputs {
    let alt_held =
        rl.is_key_down(KeyboardKey::KEY_LEFT_ALT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_ALT);
    let enter = rl.is_key_pressed(KeyboardKey::KEY_ENTER) && !alt_held;
    let start_press = gamepad_start_pressed(rl);
    let toggle = rl.is_key_pressed(KeyboardKey::KEY_ESCAPE)
        || rl.is_key_pressed(KeyboardKey::KEY_P)
        || start_press
        || (enter && !pause_open);
    let actions = controller::resolve(controls, bindings, history);
    MenuInputs {
        btn1: actions.pressed(ACTION_BTN1) || (enter && pause_open),
        btn2: actions.pressed(ACTION_BTN2),
        toggle,
        start_press,
        backspace: rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE),
        ..menu_directions(controls, bindings, history)
    }
}

/// The menu's four directions this frame: the direction actions, plus
/// the arrow keys, which navigate the engine's menu like Enter and Esc
/// even though they fire no action. An arrow bound to an action
/// fires only that action. Only the direction fields are set.
pub(super) fn menu_directions(
    controls: &ControllerFrame,
    bindings: &Bindings,
    history: &AnalogHistory,
) -> MenuInputs {
    let actions = controller::resolve(controls, bindings, history);
    let [left, right, up, down] = controller::free_arrows(&controls.keys_pressed, bindings);
    MenuInputs {
        up: actions.pressed(ACTION_UP) || up,
        down: actions.pressed(ACTION_DOWN) || down,
        left: actions.pressed(ACTION_LEFT) || left,
        right: actions.pressed(ACTION_RIGHT) || right,
        ..MenuInputs::default()
    }
}

/// Snapshots which actions are currently held, for the Tester rects to
/// light up. Returned as a fixed-size array so `draw` can read it
/// without a raylib handle. `overlay_held` (action bits) adds the touch
/// overlay's held buttons.
pub(super) fn snapshot_tester(
    controls: &ControllerFrame,
    bindings: &Bindings,
    history: &AnalogHistory,
    overlay_held: u32,
) -> [bool; ACTION_COUNT] {
    // `history` keeps the triggers' liveness, so L2/R2 light up exactly
    // when they fire.
    let actions = controller::resolve(controls, bindings, history);
    let mut out = [false; ACTION_COUNT];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = actions.down((i + 1) as u32) || overlay_held & (1 << i) != 0;
    }
    out
}

fn gamepad_start_pressed(rl: &RaylibHandle) -> bool {
    for pad in polled_gamepad_slots(rl.is_window_focused()) {
        if rl.is_gamepad_available(pad)
            && rl.is_gamepad_button_pressed(pad, GamepadButton::GAMEPAD_BUTTON_MIDDLE_RIGHT)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::PadFrame;
    use crate::input::GamepadFamily;
    use GamepadButton::*;

    /// A frame with one Xbox pad at slot 0 that pressed `pressed` this
    /// frame.
    fn pressing(pressed: &[GamepadButton]) -> ControllerFrame {
        let mut f = ControllerFrame::default();
        f.pads[0] = PadFrame {
            available: true,
            family: Some(GamepadFamily::Xbox),
            ..PadFrame::default()
        };
        for b in pressed {
            f.pads[0].buttons_down.insert(*b);
            f.pads[0].buttons_pressed.insert(*b);
        }
        f
    }

    /// What raylib queues for Android's Back (`KEY_BACK` in raylib.h).
    const BACK_CODE: u32 = 4;

    #[test]
    fn androids_back_is_found_in_the_key_queue() {
        assert!(QueuedKeys(vec![BACK_CODE]).has_system_back());
        assert!(QueuedKeys(vec![65, BACK_CODE]).has_system_back());
        assert!(!QueuedKeys(vec![65]).has_system_back());
        assert!(!QueuedKeys(vec![]).has_system_back());
    }

    #[test]
    fn a_key_queued_after_androids_back_is_still_read() {
        let keys = QueuedKeys(vec![BACK_CODE, 65]);
        assert_eq!(keys.keys().next(), Some(KeyboardKey::KEY_A));
    }

    #[test]
    fn a_tap_is_a_finger_that_lands_off_the_overlay() {
        let point = |pressed, y| {
            Some(crate::touch::TouchPoint {
                held: true,
                pressed,
                released: false,
                pos: (5.0, y),
            })
        };
        let mut touches: TouchFrame = [None; crate::touch::MAX_TOUCHES];
        assert_eq!(tap_y(&touches, 0), None);
        touches[0] = point(false, 10.0);
        assert_eq!(tap_y(&touches, 0), None, "a resting finger");
        touches[1] = point(true, 20.0);
        assert_eq!(tap_y(&touches, 0), Some(20.0));
        assert_eq!(tap_y(&touches, 0b10), None, "on an overlay button");
    }

    fn pad_config(f: &ControllerFrame, backspace: bool) -> PadConfigInputs {
        pad_config_inputs(f, &AnalogHistory::new(), false, backspace)
    }

    /// Up, down, left, right the menu reads from `f` under `keymap`.
    fn nav(f: &ControllerFrame, keymap: &Keymap) -> [bool; 4] {
        let d = menu_directions(
            f,
            &Bindings::remapped(keymap, &PadMap::default()),
            &AnalogHistory::new(),
        );
        [d.up, d.down, d.left, d.right]
    }

    fn keys_pressed(pressed: &[KeyboardKey]) -> ControllerFrame {
        let mut f = ControllerFrame::default();
        for k in pressed {
            f.keys_down.insert(*k);
            f.keys_pressed.insert(*k);
        }
        f
    }

    #[test]
    fn the_arrow_keys_and_wasd_both_navigate_the_menu() {
        use KeyboardKey::*;
        let km = Keymap::default();
        assert_eq!(
            nav(&keys_pressed(&[KEY_UP]), &km),
            [true, false, false, false]
        );
        assert_eq!(
            nav(&keys_pressed(&[KEY_DOWN]), &km),
            [false, true, false, false]
        );
        assert_eq!(
            nav(&keys_pressed(&[KEY_LEFT]), &km),
            [false, false, true, false]
        );
        assert_eq!(
            nav(&keys_pressed(&[KEY_RIGHT]), &km),
            [false, false, false, true]
        );
        assert_eq!(
            nav(&keys_pressed(&[KEY_W]), &km),
            [true, false, false, false]
        );
        assert_eq!(
            nav(&keys_pressed(&[KEY_D]), &km),
            [false, false, false, true]
        );
        // Held from an earlier frame isn't a fresh press.
        let mut held = ControllerFrame::default();
        held.keys_down.insert(KEY_UP);
        assert_eq!(nav(&held, &km), [false; 4]);
    }

    #[test]
    fn an_arrow_bound_to_an_action_only_fires_that_action_in_the_menu() {
        use KeyboardKey::*;
        let mut km = Keymap::default();
        km.overrides[ACTION_BTN1 as usize - 1] = Some(KEY_UP);
        assert_eq!(nav(&keys_pressed(&[KEY_UP]), &km), [false; 4]);
    }

    #[test]
    fn a_stick_click_undoes_the_pad_capture() {
        for click in [GAMEPAD_BUTTON_LEFT_THUMB, GAMEPAD_BUTTON_RIGHT_THUMB] {
            let pc = pad_config(&pressing(&[click]), false);
            assert!(pc.undo, "{click:?}");
            assert_eq!(pc.captured_button, None, "{click:?} is never bound");
        }
    }

    #[test]
    fn backspace_still_undoes_the_pad_capture() {
        assert!(pad_config(&pressing(&[]), true).undo);
        assert!(!pad_config(&pressing(&[]), false).undo);
    }

    #[test]
    fn select_is_a_capture_not_an_undo() {
        let pc = pad_config(&pressing(&[GAMEPAD_BUTTON_MIDDLE_LEFT]), false);
        assert_eq!(pc.captured_button, Some(GAMEPAD_BUTTON_MIDDLE_LEFT));
        assert!(!pc.undo);
    }
}

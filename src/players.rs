//! Who plays with what (ADR 0040): which device belongs to which
//! **player**, and the actions, sticks and labels of each one's own.
//!
//! A device that belongs to nobody joins on its first press of an action,
//! as the lowest free player number. A pad that disconnects frees its
//! number. [`Players::update`] runs once per frame on the frame
//! `InputState::sample` reads, and never touches raylib, so tests feed it
//! frames built by hand.

use crate::bindings::Bindings;
use crate::controller::{self, Analog, AnalogHistory, ControllerFrame, ResolvedInput};
use crate::input::{self, ACTION_COUNT, GamepadFamily, InputSource, MAX_GAMEPADS};
use crate::touch_overlay::OverlayPresses;

/// How many players can join, numbered from 1.
pub const MAX_PLAYERS: usize = 4;

/// One thing a person holds. All of the keyboard is one device, and so is
/// all of the touch overlay.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Device {
    Keyboard,
    /// The pad in this raylib slot.
    Pad(i32),
    Touch,
}

/// Every device, in the order they join when several press on one frame.
const DEVICES: [Device; MAX_GAMEPADS as usize + 2] = [
    Device::Keyboard,
    Device::Pad(0),
    Device::Pad(1),
    Device::Pad(2),
    Device::Pad(3),
    Device::Touch,
];

/// What [`Players::update`] reads for one frame.
#[derive(Copy, Clone)]
pub struct PlayersFrame<'a> {
    pub controls: &'a ControllerFrame,
    pub bindings: &'a Bindings,
    pub history: &'a AnalogHistory,
    pub overlay: &'a OverlayPresses,
    /// The pause menu is open or just closed: presses belong to it, so
    /// nobody joins and what is held stays hidden until it lifts.
    pub paused: bool,
}

/// One player's input this frame.
#[derive(Copy, Clone, Debug)]
pub struct PlayerInput {
    pub actions: ResolvedInput,
    pub analog: Analog,
    pub source: InputSource,
    mapping: [Option<&'static str>; ACTION_COUNT],
}

impl PlayerInput {
    /// Label of the player's own device's binding for `action`.
    pub fn mapping_for(&self, action: u32) -> Option<&'static str> {
        let i = action.checked_sub(1)? as usize;
        self.mapping.get(i).copied().flatten()
    }
}

/// A joined player: their device and what it reads this frame.
#[derive(Copy, Clone, Debug)]
struct Seat {
    device: Device,
    input: PlayerInput,
}

/// The joined players, by number.
#[derive(Default, Debug)]
pub struct Players {
    /// Indexed by player number - 1.
    seats: [Option<Seat>; MAX_PLAYERS],
    /// Action bits hidden per device (as in [`DEVICES`]) since the pause
    /// menu was up, until each lifts.
    swallowed: [u32; DEVICES.len()],
}

impl Players {
    /// Frees the numbers of unplugged pads, lets devices join, and reads
    /// every player's input for the frame.
    pub fn update(&mut self, frame: &PlayersFrame<'_>) {
        for seat in &mut self.seats {
            if seat.is_some_and(|s| !connected(s.device, frame.controls)) {
                *seat = None;
            }
        }
        for (device, swallowed) in DEVICES.into_iter().zip(&mut self.swallowed) {
            let raw = device_actions(device, frame);
            *swallowed = if frame.paused {
                raw.actions_down
            } else {
                *swallowed & (raw.actions_down | raw.actions_released) & !raw.actions_pressed
            };
            let actions = raw.without(*swallowed);
            let joins = !frame.paused && actions.actions_pressed != 0;
            let Some(seat) = seat_for(&mut self.seats, device, joins) else {
                continue;
            };
            *seat = Some(Seat {
                device,
                input: PlayerInput {
                    actions,
                    analog: device_analog(device, frame, raw.actions_down),
                    source: device_source(device),
                    mapping: device_mapping(device, frame),
                },
            });
        }
    }

    /// Frees every number. A device joins again on its next fresh press.
    pub fn clear(&mut self) {
        self.seats = Default::default();
    }

    /// The input of `player` (1 to [`MAX_PLAYERS`]), or `None` when
    /// nobody has that number.
    pub fn get(&self, player: usize) -> Option<&PlayerInput> {
        let seat = self.seats.get(player.checked_sub(1)?)?.as_ref()?;
        Some(&seat.input)
    }
}

/// The seat `device` sits in, or, when it `joins`, the lowest free one.
fn seat_for(
    seats: &mut [Option<Seat>; MAX_PLAYERS],
    device: Device,
    joins: bool,
) -> Option<&mut Option<Seat>> {
    let own = seats
        .iter()
        .position(|s| s.is_some_and(|s| s.device == device));
    let free = || seats.iter().position(Option::is_none).filter(|_| joins);
    let i = own.or_else(free)?;
    Some(&mut seats[i])
}

/// Only a pad can go away. An unfocused window stops reading pads but
/// doesn't unplug them.
fn connected(device: Device, controls: &ControllerFrame) -> bool {
    match device {
        Device::Pad(slot) => controls.pads[slot as usize].available,
        Device::Keyboard | Device::Touch => true,
    }
}

fn device_actions(device: Device, frame: &PlayersFrame<'_>) -> ResolvedInput {
    match device {
        Device::Keyboard => controller::resolve_keys(frame.controls, frame.bindings),
        Device::Pad(slot) => {
            controller::resolve_pad(frame.controls, frame.bindings, frame.history, slot)
        }
        Device::Touch => ResolvedInput {
            actions_down: frame.overlay.held,
            actions_pressed: frame.overlay.pressed,
            actions_released: frame.overlay.released,
        },
    }
}

fn device_analog(device: Device, frame: &PlayersFrame<'_>, held: u32) -> Analog {
    match device {
        Device::Pad(slot) => controller::pad_analog(frame.controls, frame.history, slot),
        Device::Keyboard => controller::held_analog(
            held,
            controller::arrow_stick(frame.controls, frame.bindings),
        ),
        Device::Touch => controller::held_analog(held, Default::default())
            .with_touch_sticks(frame.overlay.sticks),
    }
}

/// Touch has no source of its own (ADR 0011), so it reads as the
/// keyboard, as `input.last_source()` does on a phone with no pad.
fn device_source(device: Device) -> InputSource {
    match device {
        Device::Pad(_) => InputSource::Gamepad,
        Device::Keyboard | Device::Touch => InputSource::Keyboard,
    }
}

fn device_mapping(
    device: Device,
    frame: &PlayersFrame<'_>,
) -> [Option<&'static str>; ACTION_COUNT] {
    let family = match device {
        Device::Pad(slot) => frame.controls.pad_family(slot),
        Device::Keyboard | Device::Touch => GamepadFamily::default(),
    };
    input::mapping_table(frame.bindings, device_source(device), family)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{
        ACTION_BTN1, ACTION_BTN2, ACTION_LEFT, ACTION_R2, ACTION_RIGHT, action_bit,
    };
    use sola_raylib::prelude::*;

    const SOUTH: GamepadButton = GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN;

    /// Players fed frames by hand, with the engine's own bindings.
    #[derive(Default)]
    struct Rig {
        players: Players,
        controls: ControllerFrame,
        history: AnalogHistory,
        overlay: OverlayPresses,
        paused: bool,
    }

    impl Rig {
        fn plug(&mut self, slot: usize, family: GamepadFamily) {
            self.controls.pads[slot].available = true;
            self.controls.pads[slot].family = Some(family);
        }

        fn with_pads(slots: &[usize]) -> Self {
            let mut rig = Self::default();
            for slot in slots {
                rig.plug(*slot, GamepadFamily::Xbox);
            }
            rig
        }

        /// Runs one frame, then forgets its buttons, keys and touches.
        fn step(&mut self) {
            self.players.update(&PlayersFrame {
                controls: &self.controls,
                bindings: &Bindings::default(),
                history: &self.history,
                overlay: &self.overlay,
                paused: self.paused,
            });
            self.history.record(&self.controls);
            let pads = self.controls.pads;
            self.controls = ControllerFrame::default();
            for (pad, was) in self.controls.pads.iter_mut().zip(pads) {
                pad.available = was.available;
                pad.family = was.family;
            }
            self.overlay = OverlayPresses::default();
        }

        fn hold(&mut self, slot: usize, b: GamepadButton) {
            self.controls.pads[slot].buttons_down.insert(b);
        }

        fn press(&mut self, slot: usize) {
            self.hold(slot, SOUTH);
            self.controls.pads[slot].buttons_pressed.insert(SOUTH);
            self.step();
        }

        fn press_key(&mut self, k: KeyboardKey) {
            self.controls.keys_down.insert(k);
            self.controls.keys_pressed.insert(k);
            self.step();
        }

        fn joined(&self) -> [bool; MAX_PLAYERS] {
            std::array::from_fn(|i| self.players.get(i + 1).is_some())
        }

        fn down(&self, player: usize, action: u32) -> bool {
            self.players.get(player).unwrap().actions.down(action)
        }
    }

    #[test]
    fn pads_join_in_the_order_they_press_not_by_slot() {
        let mut rig = Rig::with_pads(&[0, 1, 2]);
        rig.step();
        assert_eq!(rig.joined(), [false; 4], "an untouched pad joins nobody");

        rig.press(2);
        assert!(rig.down(1, ACTION_BTN1), "the joining press counts");
        rig.press(1);
        assert_eq!(rig.joined(), [true, true, false, false]);
        assert!(!rig.down(1, ACTION_BTN1), "player 1 let go");
        assert!(rig.down(2, ACTION_BTN1));
    }

    #[test]
    fn the_keyboard_and_the_touch_overlay_join_like_a_pad() {
        let mut rig = Rig::with_pads(&[0]);
        rig.press(0);
        rig.press_key(KeyboardKey::KEY_J);
        assert!(rig.down(2, ACTION_BTN1) && !rig.down(1, ACTION_BTN1));

        rig.overlay.held = action_bit(ACTION_BTN2);
        rig.overlay.pressed = action_bit(ACTION_BTN2);
        rig.overlay.sticks[1] = Some((0.5, 0.0));
        rig.step();
        let touch = rig.players.get(3).unwrap();
        assert!(touch.actions.down(ACTION_BTN2));
        assert_eq!(touch.analog.sticks[1], (0.5, 0.0));
        assert_eq!(touch.source, InputSource::Keyboard);
    }

    #[test]
    fn the_left_touch_stick_joins_and_reads_its_own_tilt() {
        let mut rig = Rig::with_pads(&[]);
        rig.overlay.held = action_bit(ACTION_RIGHT);
        rig.overlay.pressed = action_bit(ACTION_RIGHT);
        rig.overlay.sticks[0] = Some((0.25, 0.0));
        rig.step();
        let touch = rig.players.get(1).expect("a tilt joins");
        assert!(touch.actions.down(ACTION_RIGHT));
        assert_eq!(touch.analog.sticks[0], (0.25, 0.0));
    }

    #[test]
    fn a_fifth_device_waits_for_a_free_number() {
        let mut rig = Rig::with_pads(&[0, 1, 2, 3]);
        for slot in 0..4 {
            rig.press(slot);
        }
        rig.press_key(KeyboardKey::KEY_J);
        assert!((1..=4).all(|p| !rig.down(p, ACTION_BTN1)));

        rig.controls.pads[1].available = false;
        rig.press_key(KeyboardKey::KEY_J);
        assert!(rig.down(2, ACTION_BTN1), "the freed number is taken");
    }

    #[test]
    fn a_pad_that_drops_and_presses_again_gets_its_number_back() {
        let mut rig = Rig::with_pads(&[0, 1]);
        rig.press(0);
        rig.press(1);
        rig.controls.pads[0].available = false;
        rig.step();
        assert_eq!(rig.joined(), [false, true, false, false]);

        rig.plug(0, GamepadFamily::Xbox);
        rig.step();
        assert!(!rig.joined()[0], "plugging in alone doesn't join");
        rig.press(0);
        assert_eq!(rig.joined(), [true, true, false, false]);
    }

    #[test]
    fn losing_focus_keeps_the_players_and_reads_their_pads_at_rest() {
        let mut rig = Rig::with_pads(&[0]);
        rig.press(0);
        rig.controls.focused = false;
        rig.hold(0, SOUTH);
        rig.step();
        assert!(rig.joined()[0] && !rig.down(1, ACTION_BTN1));
    }

    #[test]
    fn clearing_frees_every_number_until_a_fresh_press() {
        let mut rig = Rig::with_pads(&[0, 1]);
        rig.press(0);
        rig.press(1);
        rig.players.clear();
        rig.hold(1, SOUTH);
        rig.step();
        assert_eq!(rig.joined(), [false; 4], "a held button joins nobody");
        rig.press(1);
        assert_eq!(rig.joined(), [true, false, false, false]);
    }

    #[test]
    fn pause_menu_presses_join_nobody_and_never_reach_a_player() {
        let mut rig = Rig::with_pads(&[0, 1]);
        rig.press(0);
        rig.paused = true;
        rig.press(1);
        rig.press(0);
        assert_eq!(rig.joined(), [true, false, false, false]);

        // The press that closed the menu is still down.
        rig.paused = false;
        rig.hold(0, SOUTH);
        rig.hold(1, SOUTH);
        rig.step();
        assert!(!rig.down(1, ACTION_BTN1) && !rig.joined()[1]);

        // Its release is hidden too, and the next press counts.
        rig.controls.pads[0].buttons_released.insert(SOUTH);
        rig.step();
        assert!(!rig.players.get(1).unwrap().actions.released(ACTION_BTN1));
        rig.press(0);
        assert!(rig.down(1, ACTION_BTN1));
    }

    #[test]
    fn each_player_is_labelled_from_the_games_default_bindings() {
        use crate::bindings::{DefaultBindings, per_action};
        let game = DefaultBindings {
            keys: per_action(&[(ACTION_BTN1, KeyboardKey::KEY_I)]),
            buttons: per_action(&[(ACTION_BTN1, GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP)]),
        };
        let bindings = Bindings::resolve(&game, &Default::default(), &Default::default());
        let mut controls = ControllerFrame::default();
        controls.keys_down.insert(KeyboardKey::KEY_I);
        controls.keys_pressed.insert(KeyboardKey::KEY_I);
        let pad = &mut controls.pads[0];
        pad.available = true;
        pad.family = Some(GamepadFamily::Nintendo);
        for buttons in [&mut pad.buttons_down, &mut pad.buttons_pressed] {
            buttons.insert(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP);
        }
        let mut players = Players::default();
        players.update(&PlayersFrame {
            controls: &controls,
            bindings: &bindings,
            history: &AnalogHistory::default(),
            overlay: &OverlayPresses::default(),
            paused: false,
        });
        let label = |player| players.get(player).unwrap().mapping_for(ACTION_BTN1);
        assert_eq!((label(1), label(2)), (Some("I"), Some("X")));
    }

    #[test]
    fn each_player_reads_their_own_sticks_triggers_and_labels() {
        let mut rig = Rig::with_pads(&[0]);
        rig.plug(1, GamepadFamily::PlayStation);
        rig.press(0);
        rig.press(1);
        rig.controls.pads[0].axes[GamepadAxis::GAMEPAD_AXIS_LEFT_X as usize] = -1.0;
        rig.controls.pads[1].axes[GamepadAxis::GAMEPAD_AXIS_RIGHT_TRIGGER as usize] = 1.0;
        rig.step();

        let (one, two) = (rig.players.get(1).unwrap(), rig.players.get(2).unwrap());
        assert_eq!(one.analog.sticks[0], (-1.0, 0.0));
        assert_eq!(two.analog.sticks[0], (0.0, 0.0));
        assert_eq!((one.analog.triggers[1], two.analog.triggers[1]), (0.0, 1.0));
        assert!(one.actions.pressed(ACTION_LEFT) && !two.actions.down(ACTION_LEFT));
        assert!(two.actions.down(ACTION_R2) && !one.actions.down(ACTION_R2));
        assert_eq!(one.mapping_for(ACTION_BTN1), Some("A"));
        assert_eq!(two.mapping_for(ACTION_BTN1), Some("Cross"));
    }
}

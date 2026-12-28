//! Which key and which gamepad button fire each action, once every layer
//! has had its say: the player's remaps ([`Keymap`], [`PadMap`]) over the
//! engine's own [`BINDINGS`].
//!
//! [`Bindings`] is the result, and the only thing input resolves against.
//! The remaps stay apart from it in [`LayeredBindings`], so nothing but
//! what the player chose can reach the save files.

use crate::input::{ACTION_COUNT, BINDINGS, GamepadFamily, default_button};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;

/// One key or button per action, indexed by `action - 1`; `None` where a
/// layer leaves the action alone, or where nothing fires it.
pub type PerAction<T> = [Option<T>; ACTION_COUNT];

/// `over` on top of `under`. A binding in `over` takes its key or button
/// from every action in `under`, so each fires only its current owner; an
/// action that loses its binding this way has none.
fn layer<T: Copy + PartialEq>(over: &PerAction<T>, under: &PerAction<T>) -> PerAction<T> {
    std::array::from_fn(|i| over[i].or(under[i].filter(|b| !over.contains(&Some(*b)))))
}

/// The key and the gamepad button that fire each action. The left stick
/// fires the directions whatever these say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bindings {
    keys: PerAction<KeyboardKey>,
    /// On every gamepad family but Nintendo's.
    buttons: PerAction<GamepadButton>,
    /// On a Nintendo gamepad, where the engine's own `BTN1` and `BTN2`
    /// swap south and east.
    nintendo_buttons: PerAction<GamepadButton>,
}

impl Bindings {
    pub fn resolve(keymap: &Keymap, pad_map: &PadMap) -> Self {
        let buttons = |family| {
            let engine = std::array::from_fn(|i| default_button((i + 1) as u32, family));
            layer(&pad_map.overrides, &engine)
        };
        Self {
            keys: layer(&keymap.overrides, &BINDINGS.each_ref().map(|b| Some(b.key))),
            buttons: buttons(GamepadFamily::Xbox),
            nintendo_buttons: buttons(GamepadFamily::Nintendo),
        }
    }

    /// The key that fires `action`.
    pub fn key(&self, action: u32) -> Option<KeyboardKey> {
        of_action(&self.keys, action)
    }

    /// The button that fires `action` on a gamepad of `family`.
    pub fn button(&self, action: u32, family: GamepadFamily) -> Option<GamepadButton> {
        let buttons = match family {
            GamepadFamily::Nintendo => &self.nintendo_buttons,
            GamepadFamily::Xbox | GamepadFamily::PlayStation => &self.buttons,
        };
        of_action(buttons, action)
    }

    /// Whether `key` fires an action.
    pub fn binds_key(&self, key: KeyboardKey) -> bool {
        self.keys.contains(&Some(key))
    }
}

impl Default for Bindings {
    /// The engine's own, with nothing remapped.
    fn default() -> Self {
        Self::resolve(&Keymap::default(), &PadMap::default())
    }
}

/// The player's remaps and the [`Bindings`] they make, kept in step. The
/// remaps are what the capture screens start from and what is saved; the
/// result is what input resolves against.
pub struct LayeredBindings {
    keymap: Keymap,
    pad_map: PadMap,
    result: Bindings,
}

impl LayeredBindings {
    pub fn new(keymap: Keymap, pad_map: PadMap) -> Self {
        Self {
            result: Bindings::resolve(&keymap, &pad_map),
            keymap,
            pad_map,
        }
    }

    /// The player's keyboard remaps.
    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// The player's gamepad remaps.
    pub fn pad_map(&self) -> &PadMap {
        &self.pad_map
    }

    /// What input resolves against.
    pub fn result(&self) -> &Bindings {
        &self.result
    }

    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        self.result = Bindings::resolve(&self.keymap, &self.pad_map);
    }

    pub fn set_pad_map(&mut self, pad_map: PadMap) {
        self.pad_map = pad_map;
        self.result = Bindings::resolve(&self.keymap, &self.pad_map);
    }
}

fn of_action<T: Copy>(bindings: &PerAction<T>, action: u32) -> Option<T> {
    *bindings.get(action.checked_sub(1)? as usize)?
}

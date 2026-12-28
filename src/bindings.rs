//! Which key and which gamepad button fire each action, once every layer
//! has had its say: the player's remaps ([`Keymap`], [`PadMap`]) over the
//! game's defaults ([`DefaultBindings`], from `_config()`) over the
//! engine's own [`BINDINGS`].
//!
//! [`Bindings`] is the result, and the only thing input resolves against.
//! The remaps stay apart from it in [`LayeredBindings`], so nothing but
//! what the player chose can reach the save files.

use crate::input::{ACTION_COUNT, BINDINGS, GamepadFamily, engine_button};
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

/// The bindings a game starts its players on, from `_config().default_keys`
/// and `default_pad`: a layer of its own between the player's remaps and
/// the engine's bindings, and never saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultBindings {
    pub keys: PerAction<KeyboardKey>,
    /// Physical buttons, the same on every gamepad family.
    pub buttons: PerAction<GamepadButton>,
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
    pub fn resolve(game: &DefaultBindings, keymap: &Keymap, pad_map: &PadMap) -> Self {
        let engine_keys = BINDINGS.each_ref().map(|b| Some(b.key));
        let buttons = |family| {
            let engine = std::array::from_fn(|i| engine_button((i + 1) as u32, family));
            layer(&pad_map.overrides, &layer(&game.buttons, &engine))
        };
        Self {
            keys: layer(&keymap.overrides, &layer(&game.keys, &engine_keys)),
            buttons: buttons(GamepadFamily::Xbox),
            nintendo_buttons: buttons(GamepadFamily::Nintendo),
        }
    }

    /// Test-only bindings of a player with these remaps, in a game with no
    /// defaults of its own.
    #[cfg(test)]
    pub fn remapped(keymap: &Keymap, pad_map: &PadMap) -> Self {
        Self::resolve(&DefaultBindings::default(), keymap, pad_map)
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
        Self::resolve(
            &DefaultBindings::default(),
            &Keymap::default(),
            &PadMap::default(),
        )
    }
}

/// The player's remaps, the game's defaults under them, and the
/// [`Bindings`] they make, kept in step. The remaps are what the capture
/// screens start from and what is saved; the result is what input
/// resolves against.
pub struct LayeredBindings {
    game: DefaultBindings,
    keymap: Keymap,
    pad_map: PadMap,
    resolved: Bindings,
}

impl LayeredBindings {
    pub fn new(game: DefaultBindings, keymap: Keymap, pad_map: PadMap) -> Self {
        Self {
            resolved: Bindings::resolve(&game, &keymap, &pad_map),
            game,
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
    pub fn resolved(&self) -> &Bindings {
        &self.resolved
    }

    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        self.resolved = Bindings::resolve(&self.game, &self.keymap, &self.pad_map);
    }

    pub fn set_pad_map(&mut self, pad_map: PadMap) {
        self.pad_map = pad_map;
        self.resolved = Bindings::resolve(&self.game, &self.keymap, &self.pad_map);
    }
}

fn of_action<T: Copy>(bindings: &PerAction<T>, action: u32) -> Option<T> {
    *bindings.get(action.checked_sub(1)? as usize)?
}

/// Test-only layer binding just these actions.
#[cfg(test)]
pub fn per_action<T: Copy>(bound: &[(u32, T)]) -> PerAction<T> {
    let mut out = [None; ACTION_COUNT];
    for (action, b) in bound {
        out[*action as usize - 1] = Some(*b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{
        ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_L1, ACTION_L2, ACTION_LEFT,
        ACTION_R2,
    };
    use GamepadButton::*;
    use GamepadFamily::*;
    use KeyboardKey::*;

    fn game_keys(bound: &[(u32, KeyboardKey)]) -> DefaultBindings {
        DefaultBindings {
            keys: per_action(bound),
            ..DefaultBindings::default()
        }
    }

    fn game_buttons(bound: &[(u32, GamepadButton)]) -> DefaultBindings {
        DefaultBindings {
            buttons: per_action(bound),
            ..DefaultBindings::default()
        }
    }

    fn keymap(bound: &[(u32, KeyboardKey)]) -> Keymap {
        Keymap {
            overrides: per_action(bound),
        }
    }

    /// What a player who remapped nothing gets.
    fn unremapped(game: &DefaultBindings) -> Bindings {
        Bindings::resolve(game, &Keymap::default(), &PadMap::default())
    }

    #[test]
    fn a_game_default_replaces_the_engines_key_and_the_rest_stay() {
        let b = unremapped(&game_keys(&[(ACTION_BTN1, KEY_I)]));
        assert_eq!(b.key(ACTION_BTN1), Some(KEY_I));
        assert_eq!(b.key(ACTION_BTN2), Some(KEY_K));
        assert!(!b.binds_key(KEY_J));
    }

    #[test]
    fn a_game_default_takes_its_key_from_the_engines_action() {
        let b = unremapped(&game_keys(&[(ACTION_BTN1, KEY_K)]));
        assert_eq!(b.key(ACTION_BTN1), Some(KEY_K));
        assert_eq!(b.key(ACTION_BTN2), None, "K fires BTN1 only");
    }

    #[test]
    fn a_remap_wins_over_the_games_default() {
        let game = game_keys(&[(ACTION_BTN1, KEY_I)]);
        let b = Bindings::resolve(&game, &keymap(&[(ACTION_BTN1, KEY_Z)]), &PadMap::default());
        assert_eq!(b.key(ACTION_BTN1), Some(KEY_Z));
        assert!(!b.binds_key(KEY_I));
    }

    #[test]
    fn a_remap_takes_its_key_from_the_games_default_for_another_action() {
        let game = game_keys(&[(ACTION_BTN1, KEY_I)]);
        let b = Bindings::resolve(&game, &keymap(&[(ACTION_BTN3, KEY_I)]), &PadMap::default());
        assert_eq!(b.key(ACTION_BTN3), Some(KEY_I));
        assert_eq!(
            b.key(ACTION_BTN1),
            None,
            "no fall through to the engine's J"
        );
    }

    /// Remapping one action never hands another a key it didn't have.
    #[test]
    fn a_key_the_game_took_from_an_action_stays_taken_after_a_remap() {
        let game = game_keys(&[(ACTION_BTN1, KEY_K)]);
        let b = Bindings::resolve(&game, &keymap(&[(ACTION_BTN1, KEY_Z)]), &PadMap::default());
        assert_eq!(b.key(ACTION_BTN2), None);
        assert!(!b.binds_key(KEY_K));
    }

    #[test]
    fn the_triggers_can_swap() {
        let b = unremapped(&game_buttons(&[
            (ACTION_L2, GAMEPAD_BUTTON_RIGHT_TRIGGER_2),
            (ACTION_R2, GAMEPAD_BUTTON_LEFT_TRIGGER_2),
        ]));
        for family in [Xbox, PlayStation, Nintendo] {
            let button = |action| b.button(action, family);
            assert_eq!(button(ACTION_L2), Some(GAMEPAD_BUTTON_RIGHT_TRIGGER_2));
            assert_eq!(button(ACTION_R2), Some(GAMEPAD_BUTTON_LEFT_TRIGGER_2));
            assert_eq!(button(ACTION_L1), Some(GAMEPAD_BUTTON_LEFT_TRIGGER_1));
        }
    }

    #[test]
    fn a_game_default_names_the_same_button_on_every_family() {
        let b = unremapped(&game_buttons(&[(
            ACTION_BTN1,
            GAMEPAD_BUTTON_RIGHT_FACE_UP,
        )]));
        for family in [Xbox, PlayStation, Nintendo] {
            assert_eq!(
                b.button(ACTION_BTN1, family),
                Some(GAMEPAD_BUTTON_RIGHT_FACE_UP)
            );
        }
        // Unlisted, so it still swaps.
        assert_eq!(
            b.button(ACTION_BTN2, Xbox),
            Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT)
        );
        assert_eq!(
            b.button(ACTION_BTN2, Nintendo),
            Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
    }

    #[test]
    fn a_default_can_take_btn2s_button_on_one_family_and_btn1s_on_another() {
        let b = unremapped(&game_buttons(&[(
            ACTION_BTN3,
            GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
        )]));
        let without =
            |family| [ACTION_BTN1, ACTION_BTN2, ACTION_BTN4].map(|a| b.button(a, family).is_none());
        assert_eq!(without(Xbox), [false, true, false]);
        assert_eq!(without(Nintendo), [true, false, false]);
    }

    #[test]
    fn clearing_the_remaps_returns_to_the_games_defaults() {
        let game = DefaultBindings {
            keys: per_action(&[(ACTION_LEFT, KEY_Q)]),
            buttons: per_action(&[(ACTION_LEFT, GAMEPAD_BUTTON_LEFT_TRIGGER_1)]),
        };
        let mut bindings = LayeredBindings::new(
            game.clone(),
            keymap(&[(ACTION_LEFT, KEY_H)]),
            PadMap {
                overrides: per_action(&[(ACTION_LEFT, GAMEPAD_BUTTON_MIDDLE_LEFT)]),
            },
        );
        assert_eq!(bindings.resolved().key(ACTION_LEFT), Some(KEY_H));

        bindings.set_keymap(Keymap::default());
        assert_eq!(bindings.resolved().key(ACTION_LEFT), Some(KEY_Q));
        assert_eq!(
            bindings.resolved().button(ACTION_LEFT, Xbox),
            Some(GAMEPAD_BUTTON_MIDDLE_LEFT),
            "the gamepad's remaps are apart"
        );
        bindings.set_pad_map(PadMap::default());
        assert_eq!(bindings.resolved(), &unremapped(&game));
        assert_eq!(bindings.keymap(), &Keymap::default(), "none to save");
        assert_eq!(bindings.pad_map(), &PadMap::default());
    }
}

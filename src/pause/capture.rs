//! The steps Configure Keys and Configure Gamepad share: bind the actions
//! the game shows one after another, and undo. `overrides` is the staged
//! map's and `action` the index of the action awaiting its key or button,
//! always one that is shown.

use crate::bindings::PerAction;
use crate::shown_actions::ShownActions;

/// Binds `input` to `action` and moves on to the next action. True once the
/// last one is bound, and the staged map is ready to save.
///
/// Refuses an input that another shown action holds, so the player stays on
/// the same action until they pick a free one, or undo to reach the other. A
/// hidden action can't refuse one: nothing on the screen would say why. Its
/// remap gives the input up at the end, so an undo leaves it alone.
pub(super) fn bind<T: Copy + PartialEq>(
    overrides: &mut PerAction<T>,
    action: &mut usize,
    input: T,
    actions: &ShownActions,
) -> bool {
    let taken = actions
        .iter()
        .any(|(i, _)| i != *action && overrides[i] == Some(input));
    if taken {
        return false;
    }
    overrides[*action] = Some(input);
    if let Some(next) = actions.after(*action) {
        *action = next;
        return false;
    }
    let bound: Vec<Option<T>> = actions.iter().map(|(i, _)| overrides[i]).collect();
    for (i, slot) in overrides.iter_mut().enumerate() {
        if !actions.shows(i) && bound.contains(slot) {
            *slot = None;
        }
    }
    true
}

/// Goes back to the previous action and clears what it was bound to. Does
/// nothing on the first.
pub(super) fn undo<T>(overrides: &mut PerAction<T>, action: &mut usize, actions: &ShownActions) {
    if let Some(previous) = actions.before(*action) {
        *action = previous;
        overrides[previous] = None;
    }
}

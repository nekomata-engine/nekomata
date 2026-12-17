//! The encoder widget shared by the tools-window editors: a colour-coded
//! knob drawn with raylib, with one input mapping everywhere. Vertical
//! drag or the mouse wheel turns it, Ctrl gives fine steps, Shift snaps,
//! double-click opens a text box for an exact value, and right-click
//! resets it. The mapping's numbers live in [`geometry`] as pure,
//! tested functions.
//!
//! The widget knows nothing about patches: an editor lays out knobs keyed
//! by its own type (`K`), turns the [`Action`]s [`Encoders::update`]
//! reports into its own document commands, and draws each knob with
//! [`draw`] and an open text box with [`TextEntry::draw`].

pub(crate) mod geometry;

use crate::tools::theme;
use sola_raylib::prelude::*;

/// What the mouse did to one encoder this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Action {
    /// A drag started (left press): a gesture begins.
    Begin,
    /// Turned by `travel` of the sweep. Inside a drag between `Begin` and
    /// `End`; a wheel tick arrives alone, as a gesture of its own, with
    /// `tick` set, so a stepped encoder can move one step per tick.
    Turn {
        travel: f32,
        fine: bool,
        snap: bool,
        tick: bool,
    },
    /// The drag ended (left release).
    End,
    /// Right-click: back to the default value.
    Reset,
    /// Double-click: open a text box for an exact value.
    Type,
}

/// Input state for a set of encoders keyed by `K`.
pub(crate) struct Encoders<K> {
    /// The encoder being dragged and the mouse y it was last at.
    dragging: Option<(K, f32)>,
    /// The last left press: which encoder, and when.
    last_press: Option<(K, f64)>,
}

impl<K: Copy + PartialEq> Encoders<K> {
    pub(crate) fn new() -> Self {
        Encoders {
            dragging: None,
            last_press: None,
        }
    }

    /// The encoder being dragged, if any.
    pub(crate) fn dragging(&self) -> Option<K> {
        self.dragging.map(|(k, _)| k)
    }

    /// Reads the mouse against `knobs` (key and centre, all `radius`
    /// wide) and reports what happened, in order.
    pub(crate) fn update(
        &mut self,
        rl: &RaylibHandle,
        knobs: &[(K, Vector2)],
        radius: f32,
    ) -> Vec<(K, Action)> {
        let mut out = Vec::new();
        let mouse = rl.get_mouse_position();
        let fine = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
            || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
        let snap = rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT)
            || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
        let hovered = knobs
            .iter()
            .find(|(_, c)| geometry::hit((c.x, c.y), radius, (mouse.x, mouse.y)))
            .map(|(k, _)| *k);

        if let Some((key, last_y)) = &mut self.dragging {
            let dy_up = *last_y - mouse.y;
            *last_y = mouse.y;
            if dy_up != 0.0 {
                out.push((
                    *key,
                    Action::Turn {
                        travel: geometry::drag_travel(dy_up),
                        fine,
                        snap,
                        tick: false,
                    },
                ));
            }
            if !rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT) {
                out.push((*key, Action::End));
                self.dragging = None;
            }
            return out;
        }

        let Some(key) = hovered else {
            return out;
        };
        if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
            let now = rl.get_time();
            let double = matches!(self.last_press, Some((k, t))
                if k == key && now - t <= geometry::DOUBLE_CLICK_SECS);
            if double {
                self.last_press = None;
                out.push((key, Action::Type));
            } else {
                self.last_press = Some((key, now));
                self.dragging = Some((key, mouse.y));
                out.push((key, Action::Begin));
            }
        } else if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT) {
            out.push((key, Action::Reset));
        } else {
            let ticks = rl.get_mouse_wheel_move();
            if ticks != 0.0 {
                out.push((
                    key,
                    Action::Turn {
                        travel: geometry::wheel_travel(ticks),
                        fine,
                        snap,
                        tick: true,
                    },
                ));
            }
        }
        out
    }
}

/// An endless encoder: a plain ring with no sweep or fill, its pointer
/// spun round by `turned` (a full turn per 0.5), for a knob that shows a
/// change rather than a value.
pub(crate) fn draw_endless(
    d: &mut impl RaylibDraw,
    center: Vector2,
    radius: f32,
    turned: f32,
    color: Color,
    enabled: bool,
    selected: bool,
) {
    let color = if enabled { color } else { theme::BORDER };
    let (inner, outer) = (radius - 6.0, radius);
    if selected {
        d.draw_ring(
            center,
            outer + 2.0,
            outer + 4.0,
            0.0,
            360.0,
            48,
            theme::SELECTION,
        );
    }
    d.draw_ring(center, inner, outer, 0.0, 360.0, 48, theme::SURFACE_HIGH);
    d.draw_circle_v(center, inner - 4.0, theme::SURFACE_HIGH);
    let a = (-90.0 + turned / 0.5 * 360.0f32).to_radians();
    let tip = Vector2::new(
        center.x + (inner - 6.0) * a.cos(),
        center.y + (inner - 6.0) * a.sin(),
    );
    d.draw_line_ex(center, tip, 3.0, color);
}

/// Draws one encoder at sweep position `n` in its field's `color`: a track
/// arc, the filled part of the sweep, a cap and a pointer. A disabled
/// encoder is drawn without colour; a selected one gets a ring.
pub(crate) fn draw(
    d: &mut impl RaylibDraw,
    center: Vector2,
    radius: f32,
    n: f32,
    color: Color,
    enabled: bool,
    selected: bool,
) {
    let color = if enabled { color } else { theme::BORDER };
    let start = geometry::SWEEP_START_DEG;
    let end = start + geometry::SWEEP_DEG;
    let at = start + n.clamp(0.0, 1.0) * geometry::SWEEP_DEG;
    let (inner, outer) = (radius - 6.0, radius);
    if selected {
        d.draw_ring(
            center,
            outer + 2.0,
            outer + 4.0,
            0.0,
            360.0,
            48,
            theme::SELECTION,
        );
    }
    d.draw_ring(center, inner, outer, start, end, 48, theme::SURFACE_HIGH);
    if at > start {
        d.draw_ring(center, inner, outer, start, at, 48, color);
    }
    d.draw_circle_v(center, inner - 4.0, theme::SURFACE_HIGH);
    let a = geometry::pointer_angle(n);
    let tip = Vector2::new(
        center.x + (inner - 6.0) * a.cos(),
        center.y + (inner - 6.0) * a.sin(),
    );
    d.draw_line_ex(center, tip, 3.0, color);
}

/// The text box a double-click opens over an encoder.
pub(crate) struct TextEntry<K> {
    pub key: K,
    buf: String,
    /// False until the double-click that opened the box is released. The
    /// box sits beside the encoder, so raygui reads that press as a click
    /// away and would close the box on the frame it opened.
    armed: bool,
    /// The text the box opened with is all selected: typing replaces it.
    /// raygui's text box has no selection, so the box keeps this one.
    selected: bool,
}

/// What a key pressed while a box's text is all selected does to it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OnSelection {
    /// Typing, pasting or deleting: the text goes, and raygui then types
    /// the key into the empty box.
    Replace,
    /// Moving the cursor: the text stays, no longer selected.
    Deselect,
}

/// raylib key codes that type a character: space to backtick, and the
/// keypad's digits and operators (Enter, 335, commits instead).
const TYPING_KEYS: [std::ops::RangeInclusive<i32>; 3] = [32..=96, 320..=334, 336..=336];
const KEY_BACKSPACE: i32 = 259;
const KEY_DELETE: i32 = 261;
const KEY_V: i32 = 86;
const MOVING_KEYS: [i32; 4] = [262, 263, 268, 269]; // Right, Left, Home, End

/// What pressing raylib key `key` does to all-selected text, with Ctrl
/// down or not; `None` leaves it selected.
fn on_selection(key: i32, ctrl: bool) -> Option<OnSelection> {
    if key == KEY_BACKSPACE || key == KEY_DELETE || (ctrl && key == KEY_V) {
        return Some(OnSelection::Replace);
    }
    if MOVING_KEYS.contains(&key) {
        return Some(OnSelection::Deselect);
    }
    let types = TYPING_KEYS.iter().any(|keys| keys.contains(&key));
    (types && !ctrl).then_some(OnSelection::Replace)
}

/// How a text box closed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Entry {
    /// Enter: the typed text.
    Commit(String),
    /// Escape, or clicked away.
    Cancel,
}

impl<K> TextEntry<K> {
    /// Opens a text box for `key` holding `text`.
    pub(crate) fn new(key: K, text: &str) -> Self {
        let mut buf = String::with_capacity(32);
        buf.push_str(text);
        TextEntry {
            key,
            selected: !buf.is_empty(),
            buf,
            armed: false,
        }
    }

    /// Whether nothing has been typed (or everything was deleted).
    pub(crate) fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Draws the raygui text box in `bounds`; returns how it closed. The
    /// caller keeps Escape from quitting the window while one is open.
    pub(crate) fn draw(&mut self, d: &mut RaylibDrawHandle, bounds: Rectangle) -> Option<Entry> {
        if d.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
            return Some(Entry::Cancel);
        }
        if self.selected {
            self.update_selection(d);
        }
        let closed = d.gui_text_box(bounds, &mut self.buf, true);
        if self.selected {
            draw_selection(d, bounds, &self.buf);
        }
        if d.is_key_pressed(KeyboardKey::KEY_ENTER) {
            return Some(Entry::Commit(self.buf.clone()));
        }
        let armed = self.armed;
        self.armed |= !d.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT);
        (closed && armed).then_some(Entry::Cancel)
    }

    /// Before raygui reads this frame's keys: a typed key clears the
    /// selected text so raygui types into an empty box; a cursor key or a
    /// click in the box keeps the text and drops the selection.
    fn update_selection(&mut self, d: &RaylibDrawHandle) {
        let ctrl = d.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
            || d.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
        let keys = TYPING_KEYS
            .iter()
            .flat_map(|keys| keys.clone())
            .chain([KEY_BACKSPACE, KEY_DELETE])
            .chain(MOVING_KEYS);
        // SAFETY: IsKeyPressed only reads raylib's keyboard state, which
        // the window this handle borrows has set up.
        let effect = keys
            .filter(|&key| unsafe { sola_raylib::ffi::IsKeyPressed(key) })
            .filter_map(|key| on_selection(key, ctrl))
            .min_by_key(|effect| *effect != OnSelection::Replace);
        match effect {
            Some(OnSelection::Replace) => self.buf.clear(),
            Some(OnSelection::Deselect) => {}
            None if self.armed && d.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) => {}
            None => return,
        }
        self.selected = false;
    }
}

/// Draws the text raygui drew in the text box at `bounds` again, as
/// selected: on the selection colour, placed as raygui places a
/// left-aligned text box's text.
fn draw_selection(d: &mut RaylibDrawHandle, bounds: Rectangle, text: &str) {
    let border = d.gui_get_style(GuiControl::TEXTBOX, GuiControlProperty::BORDER_WIDTH) as f32;
    let padding = d.gui_get_style(GuiControl::TEXTBOX, GuiControlProperty::TEXT_PADDING) as f32;
    let size = d.gui_get_style(GuiControl::DEFAULT, GuiDefaultProperty::TEXT_SIZE) as f32;
    let spacing = d.gui_get_style(GuiControl::DEFAULT, GuiDefaultProperty::TEXT_SPACING) as f32;
    let font = d.gui_get_font();
    let width = font.measure_text(text, size, spacing).x;
    let x = bounds.x + border + padding;
    let room = (bounds.x + bounds.width - border - padding - x).max(0.0);
    let at = Vector2::new(x, (bounds.y + (bounds.height - size) / 2.0).round());
    d.draw_rectangle_rec(
        Rectangle::new(at.x, at.y, width.min(room), size),
        theme::SELECTION,
    );
    d.draw_text_ex(&font, text, at, size, spacing, theme::ON_SELECTION);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_or_deleting_replaces_selected_text() {
        for key in [48, 57, 46, 45, 65, 32, 320, 330, KEY_BACKSPACE, KEY_DELETE] {
            assert_eq!(
                on_selection(key, false),
                Some(OnSelection::Replace),
                "{key}"
            );
        }
    }

    #[test]
    fn pasting_replaces_selected_text_but_other_shortcuts_leave_it() {
        assert_eq!(on_selection(KEY_V, true), Some(OnSelection::Replace));
        assert_eq!(on_selection(65, true), None);
        assert_eq!(on_selection(67, true), None);
    }

    #[test]
    fn moving_the_cursor_keeps_the_text_but_drops_the_selection() {
        for key in MOVING_KEYS {
            assert_eq!(on_selection(key, false), Some(OnSelection::Deselect));
        }
    }

    #[test]
    fn enter_and_modifiers_leave_the_selection() {
        // Enter, keypad Enter, Left Shift, Left Control.
        for key in [257, 335, 340, 341] {
            assert_eq!(on_selection(key, false), None, "{key}");
        }
    }
}

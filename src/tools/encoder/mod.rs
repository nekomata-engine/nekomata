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
        let closed = d.gui_text_box(bounds, &mut self.buf, true);
        if d.is_key_pressed(KeyboardKey::KEY_ENTER) {
            return Some(Entry::Commit(self.buf.clone()));
        }
        let armed = self.armed;
        self.armed |= !d.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT);
        (closed && armed).then_some(Entry::Cancel)
    }
}

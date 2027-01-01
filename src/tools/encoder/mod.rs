//! The **encoder** widget shared by the tools-window editors: a
//! colour-coded dial drawn with raylib, with one input mapping everywhere.
//! Vertical drag or the mouse wheel turns it, Ctrl gives fine steps, Shift
//! snaps, double-click opens a text box for an exact value, and right-click
//! resets it. The mapping's numbers live in [`geometry`] as pure,
//! tested functions.
//!
//! The widget knows nothing about patches: an editor lays out encoders
//! keyed by its own type (`K`), turns the [`Action`]s [`Encoders::update`]
//! reports into its own document commands, and draws each encoder with
//! [`draw`] and an open text box with [`TextEntry::draw`]. It reports the
//! encoder under the mouse ([`Encoders::hovered`]) and what a drag asks
//! of the tools window ([`Encoders::grip`]): to hold the mouse, and to
//! hide and lock the cursor. [`Encoders::step`] does it all on one frame's
//! [`Input`], so it is tested without a window.
//!
//! The **small encoder** ([`draw_small`]) has its name and value under it.
//! An editor greys one out by drawing it with no value, and leaves it out
//! of the encoders it passes to [`Encoders::update`], so that nothing turns
//! it.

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

/// One frame of the input an encoder reads.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Input {
    pub(crate) mouse: Vector2,
    pub(crate) left_down: bool,
    pub(crate) left_pressed: bool,
    pub(crate) right_pressed: bool,
    /// Wheel ticks this frame, up positive.
    pub(crate) wheel: f32,
    /// Ctrl: fine steps.
    pub(crate) fine: bool,
    /// Shift: snap.
    pub(crate) snap: bool,
    /// Seconds since the window opened.
    pub(crate) now: f64,
}

impl Input {
    fn read(rl: &RaylibHandle) -> Self {
        let down = |a, b| rl.is_key_down(a) || rl.is_key_down(b);
        Input {
            mouse: rl.get_mouse_position(),
            left_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT),
            left_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT),
            right_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT),
            wheel: rl.get_mouse_wheel_move(),
            fine: down(
                KeyboardKey::KEY_LEFT_CONTROL,
                KeyboardKey::KEY_RIGHT_CONTROL,
            ),
            snap: down(KeyboardKey::KEY_LEFT_SHIFT, KeyboardKey::KEY_RIGHT_SHIFT),
            now: rl.get_time(),
        }
    }
}

/// What a set of encoders asks of the tools window this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Grip {
    /// A drag holds the mouse: no other control may hear it.
    pub(crate) holds: bool,
    /// The cursor should be hidden and locked.
    pub(crate) locks_cursor: bool,
}

impl Grip {
    /// Either grip's asks.
    pub(crate) fn or(self, other: Grip) -> Grip {
        Grip {
            holds: self.holds || other.holds,
            locks_cursor: self.locks_cursor || other.locks_cursor,
        }
    }
}

/// A drag on one encoder.
#[derive(Debug, Clone, Copy)]
struct Drag<K> {
    key: K,
    /// The mouse y it was last at.
    last_y: f32,
    /// Whether the mouse has moved since the press.
    moved: bool,
}

/// Input state for a set of encoders keyed by `K`.
pub(crate) struct Encoders<K> {
    /// The drag under way, if any.
    dragging: Option<Drag<K>>,
    /// The last left press: which encoder, and when.
    last_press: Option<(K, f64)>,
    /// The encoder the mouse was over last frame, none while dragging.
    hovered: Option<K>,
}

impl<K: Copy + PartialEq> Encoders<K> {
    pub(crate) fn new() -> Self {
        Encoders {
            dragging: None,
            last_press: None,
            hovered: None,
        }
    }

    /// The encoder the mouse is over, if any; none during a drag, which
    /// takes no other encoder.
    pub(crate) fn hovered(&self) -> Option<K> {
        self.hovered
    }

    /// The encoder being dragged, if any.
    pub(crate) fn dragging(&self) -> Option<K> {
        self.dragging.map(|d| d.key)
    }

    /// What these encoders ask of the window: see [`Grip`].
    pub(crate) fn grip(&self) -> Grip {
        Grip {
            holds: self.dragging.is_some(),
            locks_cursor: self.wants_cursor_locked(),
        }
    }

    /// Whether the cursor should be hidden and locked: from a drag's
    /// first movement until its release. A click that doesn't move, a
    /// wheel turn or a reset never asks.
    fn wants_cursor_locked(&self) -> bool {
        self.dragging.is_some_and(|d| d.moved)
    }

    /// Reads the mouse against `encoders` (key and centre, all `radius`
    /// wide) and reports what happened, in order. A drag ends when its
    /// encoder isn't among them any more.
    pub(crate) fn update(
        &mut self,
        rl: &RaylibHandle,
        encoders: &[(K, Vector2)],
        radius: f32,
    ) -> Vec<(K, Action)> {
        self.step(&Input::read(rl), encoders, radius)
    }

    /// [`Encoders::update`] on one frame's `input`.
    pub(crate) fn step(
        &mut self,
        input: &Input,
        encoders: &[(K, Vector2)],
        radius: f32,
    ) -> Vec<(K, Action)> {
        let mut out = Vec::new();
        let Input {
            mouse, fine, snap, ..
        } = *input;
        let hovered = encoders
            .iter()
            .find(|(_, c)| geometry::hit((c.x, c.y), radius, (mouse.x, mouse.y)))
            .map(|(k, _)| *k);
        self.hovered = if self.dragging.is_some() {
            None
        } else {
            hovered
        };

        if let Some(drag) = &mut self.dragging {
            // Gone from under the mouse, or greyed out: nothing turns it.
            if !encoders.iter().any(|(key, _)| *key == drag.key) {
                out.push((drag.key, Action::End));
                self.dragging = None;
                return out;
            }
            let dy_up = drag.last_y - mouse.y;
            drag.last_y = mouse.y;
            if dy_up != 0.0 {
                drag.moved = true;
                out.push((
                    drag.key,
                    Action::Turn {
                        travel: geometry::drag_travel(dy_up),
                        fine,
                        snap,
                        tick: false,
                    },
                ));
            }
            if !input.left_down {
                out.push((drag.key, Action::End));
                self.dragging = None;
            }
            return out;
        }

        let Some(key) = hovered else {
            return out;
        };
        if input.left_pressed {
            let now = input.now;
            let double = matches!(self.last_press, Some((k, t))
                if k == key && now - t <= geometry::DOUBLE_CLICK_SECS);
            if double {
                self.last_press = None;
                out.push((key, Action::Type));
            } else {
                self.last_press = Some((key, now));
                self.dragging = Some(Drag {
                    key,
                    last_y: mouse.y,
                    moved: false,
                });
                out.push((key, Action::Begin));
            }
        } else if input.right_pressed {
            out.push((key, Action::Reset));
        } else {
            let ticks = input.wheel;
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
            outer + RING,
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

/// A small encoder's radius.
pub(crate) const SMALL_RADIUS: f32 = 22.0;
/// The size of the name and value under it: half the tools window's usual
/// text, the font's own size.
const LABEL_SIZE: f32 = crate::font::MONOGRAM_SIZE as f32;
/// How far the selection ring reaches past an encoder's radius.
const RING: f32 = 4.0;
/// How many letters of a name or a value fit under a small encoder.
pub(crate) const SMALL_LETTERS: usize = 11;
/// The narrowest a small encoder's place can be: room for
/// [`SMALL_LETTERS`], each half the font's size wide.
pub(crate) const SMALL_WIDTH: f32 = SMALL_LETTERS as f32 * LABEL_SIZE / 2.0;

/// What a small encoder shows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Small<'a> {
    pub(crate) name: &'a str,
    /// Its sweep position and its value in words; `None` greys it out.
    pub(crate) value: Option<(f32, &'a str)>,
    pub(crate) color: Color,
    pub(crate) selected: bool,
}

/// What a small encoder at `center` draws: its dial with the selection
/// ring, and under it its name and value, a line each.
pub(crate) fn small_bounds(center: Vector2) -> [Rectangle; 2] {
    let up = SMALL_RADIUS + RING;
    [
        Rectangle::new(center.x - up, center.y - up, 2.0 * up, 2.0 * up),
        Rectangle::new(
            center.x - SMALL_WIDTH / 2.0,
            center.y + up,
            SMALL_WIDTH,
            2.0 * LABEL_SIZE,
        ),
    ]
}

/// Draws a small encoder at `center`, its name in its colour and its value
/// under it. Greyed out, it has no colour and a dash for its value.
pub(crate) fn draw_small(d: &mut impl RaylibDraw, font: &Font, center: Vector2, small: &Small) {
    let (n, value) = small.value.unwrap_or((0.0, "-"));
    let enabled = small.value.is_some();
    draw(
        d,
        center,
        SMALL_RADIUS,
        n,
        small.color,
        enabled,
        small.selected,
    );
    let (name_color, value_color) = if enabled {
        (small.color, theme::TEXT_DIM)
    } else {
        (theme::TEXT_MUTED, theme::TEXT_MUTED)
    };
    let [_, Rectangle { y, .. }] = small_bounds(center);
    for (text, y, color) in [
        (small.name, y, name_color),
        (value, y + LABEL_SIZE, value_color),
    ] {
        let width = font.measure_text(text, LABEL_SIZE, 0.0).x;
        // Whole pixels: the font's own size is only sharp on them.
        let at = Vector2::new((center.x - width / 2.0).round(), y.round());
        d.draw_text_ex(font, text, at, LABEL_SIZE, 0.0, color);
    }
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

    /// The text the box holds, for a tab's tests.
    #[cfg(test)]
    pub(crate) fn text(&self) -> &str {
        &self.buf
    }

    /// Draws the raygui text box in `bounds`; returns how it closed. The
    /// caller keeps Escape from opening the close dialog while one is open.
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

    const RADIUS: f32 = 20.0;
    const A: (char, Vector2) = ('a', Vector2 { x: 100.0, y: 100.0 });
    const B: (char, Vector2) = ('b', Vector2 { x: 200.0, y: 100.0 });

    /// The mouse resting at `(x, y)`, no button down.
    fn at(x: f32, y: f32) -> Input {
        Input {
            mouse: Vector2::new(x, y),
            ..Input::default()
        }
    }

    /// The left button going down at `(x, y)`.
    fn press(x: f32, y: f32) -> Input {
        Input {
            left_down: true,
            left_pressed: true,
            ..at(x, y)
        }
    }

    /// The left button held at `(x, y)`.
    fn held(x: f32, y: f32) -> Input {
        Input {
            left_down: true,
            ..at(x, y)
        }
    }

    fn step(encoders: &mut Encoders<char>, input: Input) -> Vec<(char, Action)> {
        encoders.step(&input, &[A, B], RADIUS)
    }

    fn turn(travel: f32) -> Action {
        Action::Turn {
            travel,
            fine: false,
            snap: false,
            tick: false,
        }
    }

    #[test]
    fn a_drag_begins_turns_and_ends() {
        let mut e = Encoders::new();
        assert_eq!(step(&mut e, press(100.0, 100.0)), [('a', Action::Begin)]);
        assert_eq!(
            step(&mut e, held(100.0, 90.0)),
            [('a', turn(geometry::drag_travel(10.0)))]
        );
        assert_eq!(step(&mut e, at(100.0, 90.0)), [('a', Action::End)]);
        assert_eq!(e.dragging(), None);
    }

    #[test]
    fn hover_names_the_encoder_under_the_mouse() {
        let mut e = Encoders::new();
        step(&mut e, at(205.0, 95.0));
        assert_eq!(e.hovered(), Some('b'));
        step(&mut e, at(150.0, 100.0));
        assert_eq!(e.hovered(), None);
    }

    #[test]
    fn a_drag_hovers_nothing_but_the_dragged_encoder_takes_no_other() {
        let mut e = Encoders::new();
        step(&mut e, press(100.0, 100.0));
        // Over B with the button held: B hears nothing, a press or not.
        assert!(step(&mut e, held(200.0, 100.0)).is_empty());
        assert_eq!(e.hovered(), None);
        let right = Input {
            right_pressed: true,
            wheel: 1.0,
            ..held(200.0, 100.0)
        };
        assert!(step(&mut e, right).is_empty());
        assert_eq!(e.dragging(), Some('a'));
    }

    #[test]
    fn a_drag_ends_once_its_encoder_no_longer_hears_the_mouse() {
        let mut e = Encoders::new();
        step(&mut e, press(100.0, 100.0));
        step(&mut e, held(100.0, 90.0));
        // Greyed out while the button is held: only B is left.
        let turned = e.step(&held(100.0, 80.0), &[B], RADIUS);
        assert_eq!(turned, [('a', Action::End)]);
        assert_eq!(e.grip(), Grip::default());
        // Live again, it waits for a new press.
        assert!(step(&mut e, held(100.0, 70.0)).is_empty());
    }

    #[test]
    fn a_drag_holds_the_mouse_from_its_press_until_its_release() {
        let mut e = Encoders::new();
        step(&mut e, at(100.0, 100.0));
        assert!(!e.grip().holds);
        step(&mut e, press(100.0, 100.0));
        assert!(e.grip().holds);
        step(&mut e, held(300.0, 40.0));
        assert!(e.grip().holds);
        // The release ends it; the tools window keeps the hold for the
        // release frame's draw.
        step(&mut e, at(300.0, 40.0));
        assert!(!e.grip().holds);
    }

    #[test]
    fn wheel_turns_and_resets_never_hold_the_mouse() {
        let mut e = Encoders::new();
        let wheel = Input {
            wheel: 1.0,
            ..at(100.0, 100.0)
        };
        assert!(!step(&mut e, wheel).is_empty());
        assert!(!e.grip().holds);
        let right = Input {
            right_pressed: true,
            ..at(100.0, 100.0)
        };
        assert_eq!(step(&mut e, right), [('a', Action::Reset)]);
        assert!(!e.grip().holds);
    }

    #[test]
    fn the_cursor_locks_from_a_drag_s_first_move_until_the_release() {
        let mut e = Encoders::new();
        step(&mut e, press(100.0, 100.0));
        assert!(!e.grip().locks_cursor);
        step(&mut e, held(100.0, 100.0));
        assert!(!e.grip().locks_cursor);
        step(&mut e, held(100.0, 97.0));
        assert!(e.grip().locks_cursor);
        // Back where it started, it stays locked until the release.
        step(&mut e, held(100.0, 100.0));
        assert!(e.grip().locks_cursor);
        step(&mut e, at(100.0, 100.0));
        assert!(!e.grip().locks_cursor);
    }

    #[test]
    fn clicks_wheel_turns_and_resets_leave_the_cursor_alone() {
        let mut e = Encoders::new();
        let frames = [
            press(100.0, 100.0),
            at(100.0, 100.0),
            Input {
                now: 0.1,
                ..press(100.0, 100.0)
            },
            at(100.0, 100.0),
            Input {
                wheel: 2.0,
                ..at(100.0, 100.0)
            },
            Input {
                right_pressed: true,
                ..at(100.0, 100.0)
            },
        ];
        for input in frames {
            step(&mut e, input);
            assert!(!e.grip().locks_cursor, "{input:?}");
        }
    }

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

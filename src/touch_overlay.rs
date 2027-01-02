//! The **touch overlay**: on-screen buttons a touch point presses like
//! gamepad buttons.
//!
//! Pure core: [`layout`] places the buttons in window pixels and
//! [`TouchOverlay::update`] hit-tests the finger tracker's touch points
//! against them, and against the zones of the **touch sticks** the game
//! asks for (`_config().touch_stick`). [`TouchOverlay::draw`] is a
//! thin raylib layer over the layout; the session folds the presses
//! into the input snapshot.

use crate::controller::{Stick, axis_past, radial_deadzone};
use crate::images::ImageTextures;
use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_DOWN, ACTION_L1, ACTION_L2,
    ACTION_LEFT, ACTION_R1, ACTION_R2, ACTION_RIGHT, ACTION_SELECT, ACTION_UP, action_bit,
};
use crate::touch::TouchFrame;
use sola_raylib::prelude::*;

/// The margin around the overlay, as a fraction of the window's short
/// side.
const MARGIN: f32 = 0.05;
/// The top row's height (shoulders, SELECT, pause), as a fraction of
/// the short side.
const TOP_ROW_H: f32 = 0.08;
/// The gap between neighbouring top-row buttons, and below the row, as
/// a fraction of the short side.
const GAP: f32 = 0.02;

/// A rectangle in window pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// What an overlay button does when a finger is on it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OverlayButton {
    /// Presses input action `ACTION_*`, as a key or gamepad button would.
    Action(u32),
    /// Opens and closes the pause menu, like Esc. Invisible to the game.
    Pause,
}

/// The directions: the d-pad's buttons, or the left touch stick's tilt.
const DIRECTIONS: u32 = action_bit(ACTION_LEFT)
    | action_bit(ACTION_RIGHT)
    | action_bit(ACTION_UP)
    | action_bit(ACTION_DOWN);

/// The left touch stick's place in a pair of them; the right one is next.
const LEFT: usize = 0;

/// Which **touch sticks** a game asks for (`_config().touch_stick`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct TouchSticks {
    /// The one for moving: `input.stick(1)` and the direction actions.
    pub left: bool,
    /// The one for aiming: `input.stick(2)`.
    pub right: bool,
}

impl TouchSticks {
    fn any(self) -> bool {
        self.left || self.right
    }
}

/// The overlay's buttons for one window size, in window pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    buttons: Vec<(OverlayButton, Rect)>,
    /// Where a finger landing off every button grabs each touch stick,
    /// left then right; `None` for one the game doesn't have.
    stick_zones: [Option<Rect>; 2],
    /// Where the left stick's ring shows while no finger holds it.
    stick_rest: (f32, f32),
    /// How far, in window pixels, a stick finger drags for full tilt.
    stick_radius: f32,
}

impl Layout {
    pub fn buttons(&self) -> &[(OverlayButton, Rect)] {
        &self.buttons
    }

    /// The touch stick a finger landing at `pos` grabs, if it's on no
    /// button.
    fn stick_at(&self, pos: (f32, f32)) -> Option<usize> {
        self.stick_zones
            .iter()
            .position(|z| z.is_some_and(|z| z.contains(pos)))
    }

    /// The button under window position `pos`, if any.
    pub fn button_at(&self, pos: (f32, f32)) -> Option<OverlayButton> {
        self.buttons
            .iter()
            .find(|(_, r)| r.contains(pos))
            .map(|(b, _)| *b)
    }
}

/// Places the buttons for `actions` (an action bitmask, bit `i` = action
/// `i + 1`) in a `window_w` x `window_h` window: the d-pad bottom-left,
/// the BTN1–4 face diamond bottom-right (BTN1 south, BTN2 east, BTN3
/// north, BTN4 west), L1/R1 in the top corners with L2/R2 just inside
/// them, the pause button top-centre when `pause` is set (the game has
/// the pause menu on) and SELECT just left of it. Sizes come from the
/// window's short side, so the buttons stay thumb-sized in either
/// orientation. Only the listed actions get a button; the others leave a
/// gap in the fixed layout. No actions means no buttons, so no pause
/// button either; [`TouchOverlay::layout`] adds the touch sticks'
/// zones, and the pause button for a stick without buttons.
pub fn layout(window_w: f32, window_h: f32, actions: u32, pause: bool) -> Layout {
    let short = window_w.min(window_h);
    // Proportions of the short side. Bottom row: the d-pad (3 cells),
    // the face diamond (2 steps and a button) and both margins take
    // 0.87 of it. Top row: the shoulder pairs (2 x 0.12 + 0.02 each),
    // SELECT (0.10 + 0.02), the pause button (0.12) and both margins
    // take 0.98 of it. So no two buttons meet, even in a window as
    // narrow as it is short.
    let margin = short * MARGIN;
    let cell = short * 0.12;
    let face = short * 0.13;
    let step = short * 0.14;
    let (sw, sh, sgap) = (short * 0.12, short * TOP_ROW_H, short * GAP);
    let select_w = short * 0.10;

    let pad_x = margin;
    let pad_y = window_h - margin - 3.0 * cell;
    let pad = |col: f32, row: f32| Rect {
        x: pad_x + col * cell,
        y: pad_y + row * cell,
        w: cell,
        h: cell,
    };
    // The face diamond: each button one step from the centre.
    let (cx, cy) = (
        window_w - margin - step - face / 2.0,
        window_h - margin - step - face / 2.0,
    );
    let face_at = |dx: f32, dy: f32| Rect {
        x: cx + dx * step - face / 2.0,
        y: cy + dy * step - face / 2.0,
        w: face,
        h: face,
    };
    let top = |x: f32, w: f32| Rect {
        x,
        y: margin,
        w,
        h: sh,
    };
    let pause_rect = pause_button(window_w, window_h);
    let placed = [
        (ACTION_LEFT, pad(0.0, 1.0)),
        (ACTION_RIGHT, pad(2.0, 1.0)),
        (ACTION_UP, pad(1.0, 0.0)),
        (ACTION_DOWN, pad(1.0, 2.0)),
        (ACTION_BTN1, face_at(0.0, 1.0)),
        (ACTION_BTN2, face_at(1.0, 0.0)),
        (ACTION_BTN3, face_at(0.0, -1.0)),
        (ACTION_BTN4, face_at(-1.0, 0.0)),
        (ACTION_L1, top(margin, sw)),
        (ACTION_L2, top(margin + sw + sgap, sw)),
        (ACTION_R1, top(window_w - margin - sw, sw)),
        (ACTION_R2, top(window_w - margin - 2.0 * sw - sgap, sw)),
        (ACTION_SELECT, top(pause_rect.x - sgap - select_w, select_w)),
    ];
    let mut buttons: Vec<_> = placed
        .into_iter()
        .filter(|(a, _)| actions & action_bit(*a) != 0)
        .map(|(a, r)| (OverlayButton::Action(a), r))
        .collect();
    if pause && !buttons.is_empty() {
        buttons.push((OverlayButton::Pause, pause_rect));
    }
    Layout {
        buttons,
        stick_zones: [None; 2],
        stick_rest: (pad_x + 1.5 * cell, pad_y + 1.5 * cell),
        stick_radius: short * 0.12,
    }
}

/// The pause button, top-centre on the shoulder row.
fn pause_button(window_w: f32, window_h: f32) -> Rect {
    let short = window_w.min(window_h);
    let pw = short * 0.12;
    Rect {
        x: (window_w - pw) / 2.0,
        y: short * MARGIN,
        w: pw,
        h: short * TOP_ROW_H,
    }
}

/// A touch stick's zone: its half of the window, in either orientation.
/// The buttons there (the shoulders, the face diamond) win their own
/// hit-test.
fn stick_zone_rect(stick: usize, window_w: f32, window_h: f32) -> Rect {
    Rect {
        x: stick as f32 * window_w / 2.0,
        y: 0.0,
        w: window_w / 2.0,
        h: window_h,
    }
}

/// What the overlay did with this frame's touch points.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct OverlayPresses {
    /// Action bits (bit `i` = action `i + 1`) held, pressed and released
    /// through the overlay this frame, ready to OR into the snapshot.
    pub held: u32,
    pub pressed: u32,
    pub released: u32,
    /// Touch indices (bit `i` = index `i + 1`) the overlay owns this
    /// frame, release frame included. The game never sees them.
    pub owned: u8,
    /// The overlay owns the finger driving the web's synthesised mouse
    /// (the first finger down on an empty screen), so the left mouse
    /// button's down, pressed and released should be hidden.
    pub owns_mouse: bool,
    /// A finger landed on the pause button this frame (one sliding onto
    /// it doesn't count). The session counts it as the pause menu's
    /// toggle, like Esc; it sets no action bit, so the game can't read it.
    pub pause_pressed: bool,
    /// The touch sticks, left then right, as `x, y` in `-1..1`; `None`
    /// for one no finger holds. They feed `input.stick(1)` and
    /// `input.stick(2)`. The directions the left one holds are in the
    /// action bits too.
    pub sticks: [Option<Stick>; 2],
}

/// The finger holding a touch stick: its touch index, where it
/// landed (the stick's centre) and where it is now, in window pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
struct StickFinger {
    index: usize,
    origin: (f32, f32),
    pos: (f32, f32),
}

impl StickFinger {
    /// How far the stick is tilted, `radius` pixels being full tilt: a
    /// length of 1 at most, before the deadzone.
    fn tilt(&self, radius: f32) -> Stick {
        let (x, y) = (
            (self.pos.0 - self.origin.0) / radius,
            (self.pos.1 - self.origin.1) / radius,
        );
        let len = x.hypot(y).max(1.0);
        (x / len, y / len)
    }
}

/// The directions (action bits) a stick tilted by `x, y` holds, by the
/// same rule as a gamepad's left stick.
fn tilted_directions((x, y): Stick) -> u32 {
    [
        (ACTION_LEFT, x, -1),
        (ACTION_RIGHT, x, 1),
        (ACTION_UP, y, -1),
        (ACTION_DOWN, y, 1),
    ]
    .into_iter()
    .filter(|(_, v, sign)| axis_past(*v, *sign))
    .fold(0, |bits, (a, ..)| bits | action_bit(a))
}

/// The overlay's state across frames: which actions it shows, whether
/// it's visible yet (from the first frame or since a touch), and which
/// fingers it owns.
pub struct TouchOverlay {
    buttons: u32,
    pause: bool,
    sticks: TouchSticks,
    /// The finger on each touch stick, left then right.
    stick_fingers: [Option<StickFinger>; 2],
    /// Owned fingers (bit `i` = index `i + 1`) that press nothing: a
    /// stick finger the pause menu took the stick from. Hidden from the
    /// game until they lift, like a held button swallowed at close.
    inert: u8,
    visible: bool,
    owned: u8,
    primary: Option<usize>,
    held: u32,
    pause_held: bool,
    /// The pause menu was up at the last update, so the sticks don't work.
    menu_open: bool,
}

impl TouchOverlay {
    /// An overlay showing buttons for `buttons` (an action bitmask),
    /// plus the pause button when `pause` is set. No buttons means no
    /// overlay: it never appears or owns a finger.
    pub fn new(buttons: u32, pause: bool) -> Self {
        Self {
            buttons,
            pause,
            sticks: TouchSticks::default(),
            stick_fingers: [None; 2],
            inert: 0,
            visible: false,
            owned: 0,
            primary: None,
            held: 0,
            pause_held: false,
            menu_open: false,
        }
    }

    /// Adds the **touch sticks**: a finger landing in a stick's half of
    /// the screen, off every button, drives it. The left one is
    /// `input.stick(1)` and holds the directions, so it replaces the
    /// d-pad; the right one is `input.stick(2)`. With a stick, an overlay
    /// without buttons still appears.
    pub fn with_sticks(mut self, sticks: TouchSticks) -> Self {
        self.sticks = sticks;
        if sticks.left {
            self.buttons &= !DIRECTIONS;
        }
        self
    }

    /// Whether the overlay has anything to show: buttons or a stick.
    fn is_empty(&self) -> bool {
        self.buttons == 0 && !self.sticks.any()
    }

    /// Shows the overlay from the first frame instead of waiting for a
    /// touch: where the main pointer is a finger, waiting only hides the
    /// controls the player needs. No buttons and no stick
    /// still means no overlay.
    pub fn shown_from_first_frame(mut self) -> Self {
        self.visible = !self.is_empty();
        self
    }

    /// Hidden until the first touch, unless shown from the first frame,
    /// then visible for good.
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Whether an owned finger was on the pause button at the last
    /// update.
    #[cfg(test)]
    fn pause_held(&self) -> bool {
        self.pause_held
    }

    /// Whether the overlay shows a button for `action`.
    fn has_button(&self, action: u32) -> bool {
        self.buttons & action_bit(action) != 0
    }

    /// Whether the player can use the pause menu with the overlay's
    /// buttons. With the left stick there is no d-pad to pick a row with,
    /// so the player taps the rows.
    pub fn has_menu_buttons(&self) -> bool {
        self.has_button(ACTION_BTN1) && self.has_button(ACTION_BTN2) && !self.sticks.left
    }

    /// The buttons, and the sticks' zones, for a `window_w` x `window_h`
    /// window.
    pub fn layout(&self, window_w: f32, window_h: f32) -> Layout {
        let mut l = layout(window_w, window_h, self.buttons, self.pause);
        for (i, on) in [self.sticks.left, self.sticks.right]
            .into_iter()
            .enumerate()
        {
            l.stick_zones[i] = on.then(|| stick_zone_rect(i, window_w, window_h));
        }
        if self.sticks.any() && self.pause && self.buttons == 0 {
            l.buttons
                .push((OverlayButton::Pause, pause_button(window_w, window_h)));
        }
        l
    }

    /// Draws the overlay over a `window_w` x `window_h` window, once it's
    /// visible, with the buttons held on the last update drawn pressed. The left stick, which stands where the d-pad would,
    /// shows faintly while it's free. Skins come from `images` (see
    /// [`draw_layout`]).
    pub fn draw(
        &self,
        d: &mut impl RaylibDraw,
        window_w: f32,
        window_h: f32,
        images: &ImageTextures,
    ) {
        if !self.visible {
            return;
        }
        let layout = self.layout(window_w, window_h);
        draw_layout(d, &layout, self.held, self.pause_held, images);
        let r = layout.stick_radius;
        for f in self.stick_fingers.iter().flatten() {
            draw_stick(d, f.origin, f.pos, r, 1.0, images);
        }
        if self.shows_resting_stick() {
            draw_stick(d, layout.stick_rest, layout.stick_rest, r, 0.5, images);
        }
    }

    /// Whether the left stick shows at rest, so the player finds it.
    fn shows_resting_stick(&self) -> bool {
        self.sticks.left && self.stick_fingers[LEFT].is_none() && !self.menu_open
    }

    /// Hit-tests one frame of tracked touch points (window pixels)
    /// against `layout`. A finger that lands on a button is owned until
    /// it lifts, and presses whichever button it is over as it slides.
    /// A finger that lands in a stick's zone, off every button, while no
    /// other finger holds that stick, is owned too and drives the stick:
    /// its drag from where it landed, over the layout's stick radius,
    /// through the pad's radial deadzone. It presses no button, but the
    /// left stick holds the directions it's tilted in. A finger
    /// that lands anywhere else is never owned. The touch that
    /// first reveals the overlay is an ordinary touch point, since the
    /// player couldn't see the buttons yet.
    ///
    /// While `menu_open` (the pause menu is up), the sticks don't start
    /// and rest; a finger holding one as the menu opens stays owned but
    /// presses nothing until it lifts.
    pub fn update(
        &mut self,
        layout: &Layout,
        touches: &TouchFrame,
        menu_open: bool,
    ) -> OverlayPresses {
        if self.is_empty() {
            return OverlayPresses::default();
        }
        self.menu_open = menu_open;
        if !self.visible {
            self.visible = touches.iter().any(Option::is_some);
            return OverlayPresses::default();
        }

        // The first finger down on an empty screen drives the web's
        // synthesised mouse until it lifts.
        let others_down = |i: usize| {
            touches
                .iter()
                .enumerate()
                .any(|(j, p)| j != i && p.is_some_and(|p| p.held && !p.pressed))
        };
        if self
            .primary
            .is_some_and(|i| touches[i].is_none_or(|p| p.pressed))
        {
            self.primary = None;
        }
        if self.primary.is_none() {
            self.primary = touches
                .iter()
                .enumerate()
                .position(|(i, p)| p.is_some_and(|p| p.pressed) && !others_down(i));
        }

        // A stick finger lets go once it lifts (the index may come back
        // on a new finger the very next frame).
        for finger in &mut self.stick_fingers {
            if finger.is_some_and(|f| touches[f.index].is_none_or(|p| p.pressed || !p.held)) {
                *finger = None;
            }
            if menu_open && let Some(f) = finger.take() {
                self.inert |= 1 << f.index;
            }
        }

        let mut held = 0;
        let mut pause_held = false;
        let mut pause_landed = false;
        for (i, p) in touches.iter().enumerate() {
            let bit = 1u8 << i;
            let Some(p) = p else {
                self.owned &= !bit;
                self.inert &= !bit;
                continue;
            };
            if p.pressed {
                // A new finger: owned only if it landed on a button, or
                // on a free stick.
                self.owned &= !bit;
                self.inert &= !bit;
                if layout.button_at(p.pos).is_some() {
                    self.owned |= bit;
                } else if !menu_open
                    && let Some(stick) = layout.stick_at(p.pos)
                    && self.stick_fingers[stick].is_none()
                {
                    self.owned |= bit;
                    self.stick_fingers[stick] = Some(StickFinger {
                        index: i,
                        origin: p.pos,
                        pos: p.pos,
                    });
                }
            }
            let mut on_sticks = self.stick_fingers.iter_mut().flatten();
            if let Some(f) = on_sticks.find(|f| f.index == i) {
                f.pos = p.pos;
                continue;
            }
            if self.inert & bit != 0 {
                continue;
            }
            if self.owned & bit != 0 && p.held {
                match layout.button_at(p.pos) {
                    Some(OverlayButton::Action(a)) => held |= action_bit(a),
                    Some(OverlayButton::Pause) => {
                        pause_held = true;
                        pause_landed |= p.pressed;
                    }
                    None => {}
                }
            }
        }

        let tilts = self
            .stick_fingers
            .map(|f| f.map(|f| f.tilt(layout.stick_radius)));
        held |= tilts[LEFT].map_or(0, tilted_directions);

        let presses = OverlayPresses {
            held,
            pressed: held & !self.held,
            released: self.held & !held,
            owned: self.owned,
            owns_mouse: self.primary.is_some_and(|i| self.owned & (1 << i) != 0),
            pause_pressed: pause_landed && !self.pause_held,
            sticks: tilts.map(|t| t.map(|(x, y)| radial_deadzone(x, y))),
        };
        self.held = held;
        self.pause_held = pause_held;
        presses
    }
}

/// Draws `layout` in window pixels. A button with an image named
/// `touch_<ACTION>` (e.g. `touch_BTN1`) draws it stretched to its
/// rectangle; any other button gets the default shape. The pause
/// button's image is `touch_PAUSE`. Buttons in `held` (action bits)
/// draw pressed, and the pause button while `pause_down`.
fn draw_layout(
    d: &mut impl RaylibDraw,
    layout: &Layout,
    held: u32,
    pause_down: bool,
    images: &ImageTextures,
) {
    for (button, r) in layout.buttons() {
        let (name, down) = match *button {
            OverlayButton::Action(action) => (
                crate::input::ACTION_NAMES[action as usize - 1],
                held & action_bit(action) != 0,
            ),
            OverlayButton::Pause => ("PAUSE", pause_down),
        };
        let dest = Rectangle::new(r.x, r.y, r.w, r.h);
        if let Some(tex) = images.find(&format!("touch_{name}")) {
            let src = Rectangle::new(0.0, 0.0, tex.width as f32, tex.height as f32);
            let tint = if down { Color::LIGHTGRAY } else { Color::WHITE };
            d.draw_texture_pro(tex, src, dest, Vector2::zero(), 0.0, tint);
            continue;
        }
        let fill = Color::new(255, 255, 255, if down { 150 } else { 70 });
        let mark = Color::new(255, 255, 255, if down { 230 } else { 160 });
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let OverlayButton::Action(action) = *button else {
            // Pause: a pill with two bars, like a media pause icon.
            d.draw_rectangle_rounded(dest, 0.5, 6, fill);
            let (bw, bh) = (r.h * 0.14, r.h * 0.5);
            for dx in [-bw * 1.5, bw * 0.5] {
                d.draw_rectangle_v(
                    Vector2::new(cx + dx, cy - bh / 2.0),
                    Vector2::new(bw, bh),
                    mark,
                );
            }
            continue;
        };
        match face(action) {
            Face::Arrow(dir) => {
                d.draw_rectangle_rounded(dest, 0.25, 6, fill);
                let [a, b, c] = arrow_triangle((cx, cy), dir, r.w.min(r.h) * 0.28);
                d.draw_triangle(a, b, c, mark);
            }
            Face::Label(label) => {
                let radius = r.w.min(r.h) / 2.0;
                d.draw_circle_v(Vector2::new(cx, cy), radius, fill);
                draw_label(d, label, (cx, cy), (radius * 0.9) as i32, mark);
            }
            Face::Pill(label) => {
                d.draw_rectangle_rounded(dest, 0.5, 6, fill);
                draw_label(d, label, (cx, cy), (r.h * 0.5) as i32, mark);
            }
        }
    }
}

/// Draws a touch stick: a ring of `radius` around `origin`, where
/// the finger landed, and a knob under the finger, kept inside the ring,
/// both `opacity` as visible as a stick in use.
/// An image named `touch_STICK` replaces the ring and one named
/// `touch_KNOB` the knob, each stretched to its square.
fn draw_stick(
    d: &mut impl RaylibDraw,
    origin: (f32, f32),
    pos: (f32, f32),
    radius: f32,
    opacity: f32,
    images: &ImageTextures,
) {
    let white = |alpha: f32| Color::new(255, 255, 255, (alpha * opacity) as u8);
    let (dx, dy) = (pos.0 - origin.0, pos.1 - origin.1);
    let scale = (radius / dx.hypot(dy)).min(1.0);
    let knob = (origin.0 + dx * scale, origin.1 + dy * scale);
    let knob_r = radius * 0.45;
    for (name, c, r, alpha) in [
        ("touch_STICK", origin, radius, 70.0),
        ("touch_KNOB", knob, knob_r, 150.0),
    ] {
        if let Some(tex) = images.find(name) {
            let src = Rectangle::new(0.0, 0.0, tex.width as f32, tex.height as f32);
            let dest = Rectangle::new(c.0 - r, c.1 - r, 2.0 * r, 2.0 * r);
            d.draw_texture_pro(tex, src, dest, Vector2::zero(), 0.0, white(255.0));
        } else {
            d.draw_circle_v(Vector2::new(c.0, c.1), r, white(alpha));
        }
    }
}

/// Draws `label` in raylib's default font, `size` pixels tall, centred
/// on `c`. The default font is about half as wide as it is tall.
fn draw_label(d: &mut impl RaylibDraw, label: &str, c: (f32, f32), size: i32, color: Color) {
    let half_w = label.len() as f32 * size as f32 * 0.25;
    d.draw_text(
        label,
        (c.0 - half_w) as i32,
        (c.1 - size as f32 * 0.5) as i32,
        size,
        color,
    );
}

/// What an action button's default look shows.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Face {
    /// A d-pad cell: an arrow along this unit vector.
    Arrow((f32, f32)),
    /// A face button: a round button with this label.
    Label(&'static str),
    /// A shoulder button or SELECT: a pill with this label.
    Pill(&'static str),
}

fn face(action: u32) -> Face {
    match action {
        ACTION_LEFT => Face::Arrow((-1.0, 0.0)),
        ACTION_RIGHT => Face::Arrow((1.0, 0.0)),
        ACTION_UP => Face::Arrow((0.0, -1.0)),
        ACTION_DOWN => Face::Arrow((0.0, 1.0)),
        ACTION_BTN1 => Face::Label("1"),
        ACTION_BTN2 => Face::Label("2"),
        ACTION_BTN3 => Face::Label("3"),
        ACTION_BTN4 => Face::Label("4"),
        ACTION_L1 => Face::Pill("L1"),
        ACTION_L2 => Face::Pill("L2"),
        ACTION_R1 => Face::Pill("R1"),
        ACTION_R2 => Face::Pill("R2"),
        ACTION_SELECT => Face::Pill("SEL"),
        _ => Face::Label("?"),
    }
}

/// A triangle centred on `c` pointing along unit vector `dir`, its
/// vertices in raylib's counter-clockwise (on screen) order.
fn arrow_triangle(c: (f32, f32), dir: (f32, f32), size: f32) -> [Vector2; 3] {
    let (dx, dy) = dir;
    let (px, py) = (-dy, dx);
    let tip = Vector2::new(c.0 + dx * size, c.1 + dy * size);
    let back = (c.0 - dx * size * 0.7, c.1 - dy * size * 0.7);
    let b1 = Vector2::new(back.0 + px * size, back.1 + py * size);
    let b2 = Vector2::new(back.0 - px * size, back.1 - py * size);
    let cross = (b1.x - tip.x) * (b2.y - tip.y) - (b1.y - tip.y) * (b2.x - tip.x);
    if cross < 0.0 {
        [tip, b1, b2]
    } else {
        [tip, b2, b1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Resolution;
    use crate::input::ACTION_COUNT;
    use crate::render::canvas_backing_size;
    use crate::touch::{FingerTracker, RawTouch};
    use crate::ui_scale::HIGH_RESOLUTIONS;

    /// Every action: the d-pad, BTN1–4, the shoulders and SELECT.
    const ALL: u32 = (1 << ACTION_COUNT) - 1;

    #[test]
    fn an_overlay_shown_from_the_first_frame_is_visible_before_any_touch() {
        assert!(!TouchOverlay::new(ALL, true).visible());
        assert!(
            TouchOverlay::new(ALL, true)
                .shown_from_first_frame()
                .visible()
        );
        assert!(
            !TouchOverlay::new(0, true)
                .shown_from_first_frame()
                .visible()
        );
    }

    #[test]
    fn the_overlay_reports_which_actions_it_has_buttons_for() {
        let overlay = TouchOverlay::new(action_bit(ACTION_LEFT) | action_bit(ACTION_BTN1), true);
        assert!(overlay.has_button(ACTION_LEFT));
        assert!(overlay.has_button(ACTION_BTN1));
        assert!(!overlay.has_button(ACTION_BTN2));
    }

    fn actions_of(l: &Layout) -> Vec<u32> {
        l.buttons()
            .iter()
            .filter_map(|(b, _)| match b {
                OverlayButton::Action(a) => Some(*a),
                OverlayButton::Pause => None,
            })
            .collect()
    }

    fn rect_of(l: &Layout, action: u32) -> Rect {
        l.buttons()
            .iter()
            .find(|(b, _)| *b == OverlayButton::Action(action))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("no button for action {action}"))
    }

    fn centre(r: Rect) -> (f32, f32) {
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// The overlay a `game` has on a web page, where the canvas covers a
    /// `css_w` x `css_h` screen: its layout, and window pixels to one pixel
    /// of the page.
    fn on_a_page(css_w: f32, css_h: f32, dpr: f64, game: (f32, f32)) -> (Layout, f32) {
        let game = Resolution {
            w: game.0,
            h: game.1,
        };
        let (w, h) = canvas_backing_size(css_w.into(), css_h.into(), dpr, game, (0, 0)).unwrap();
        let sticks = TouchSticks {
            left: false,
            right: true,
        };
        let overlay = TouchOverlay::new(ALL, true).with_sticks(sticks);
        (overlay.layout(w as f32, h as f32), w as f32 / css_w)
    }

    /// A 320x180 game's controls are the measure: a thumb is as large on
    /// the screen whatever the game's resolution.
    #[test]
    fn a_large_games_controls_are_as_large_on_a_phone_as_a_small_ones_and_in_the_same_places() {
        const PHONES: [(f32, f32, f64); 3] = [
            (412.0, 915.0, 2.625),
            (390.0, 844.0, 3.0),
            (360.0, 640.0, 1.0),
        ];
        for (short, long, dpr) in PHONES {
            for (css_w, css_h) in [(short, long), (long, short)] {
                let (small, small_px) = on_a_page(css_w, css_h, dpr, (320.0, 180.0));
                for (w, h) in HIGH_RESOLUTIONS {
                    for game in [(w, h), (h, w)] {
                        let (large, px) = on_a_page(css_w, css_h, dpr, game);
                        let case = format!("{game:?} on {css_w}x{css_h}");
                        // Canvases have whole pixels, so their proportions
                        // are a little off the page's.
                        let same = |a: f32, b: f32| {
                            assert!((a / px - b / small_px).abs() < 1.0, "{a} and {b}: {case}");
                        };
                        for ((button, l), (_, s)) in large.buttons().iter().zip(small.buttons()) {
                            same(l.x, s.x);
                            same(l.y, s.y);
                            same(l.w, s.w);
                            same(l.h, s.h);
                            // A finger there in the small game is on the
                            // same button in the large one.
                            let (x, y) = centre(*s);
                            let finger = (x / small_px * px, y / small_px * px);
                            assert_eq!(large.button_at(finger), Some(*button), "{case}");
                        }
                        same(large.stick_radius, small.stick_radius);
                        same(large.stick_rest.0, small.stick_rest.0);
                        same(large.stick_rest.1, small.stick_rest.1);
                    }
                }
            }
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    /// Phone portrait and landscape, tablet, desktop-ish, the default
    /// game resolution (320x180), and an extremely narrow window.
    const WINDOWS: [(f32, f32); 7] = [
        (390.0, 844.0),
        (844.0, 390.0),
        (1024.0, 768.0),
        (1280.0, 720.0),
        (320.0, 180.0),
        (200.0, 1000.0),
        (1000.0, 200.0),
    ];

    fn pause_rect(l: &Layout) -> Option<Rect> {
        l.buttons()
            .iter()
            .find(|(b, _)| *b == OverlayButton::Pause)
            .map(|(_, r)| *r)
    }

    #[test]
    fn the_pause_button_sits_top_centre_when_the_pause_menu_is_on() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, action_bit(ACTION_BTN1), true);
            let r = pause_rect(&l).unwrap_or_else(|| panic!("no pause button in {w}x{h}"));
            let (x, y) = centre(r);
            assert!((x - w / 2.0).abs() < 0.5, "pause not centred in {w}x{h}");
            assert!(y < h / 2.0, "pause not at the top in {w}x{h}");
            assert!(r.y >= 0.0 && r.y + r.h <= h && r.x >= 0.0 && r.x + r.w <= w);
        }
    }

    #[test]
    fn there_is_no_pause_button_without_the_pause_menu_or_any_button() {
        assert_eq!(
            pause_rect(&layout(1280.0, 720.0, action_bit(ACTION_BTN1), false)),
            None
        );
        assert!(layout(1280.0, 720.0, 0, true).buttons().is_empty());
    }

    #[test]
    fn only_the_listed_buttons_are_laid_out() {
        let l = layout(
            1280.0,
            720.0,
            action_bit(ACTION_LEFT) | action_bit(ACTION_BTN2),
            false,
        );
        let mut got = actions_of(&l);
        got.sort();
        assert_eq!(got, vec![ACTION_LEFT, ACTION_BTN2]);
        assert!(layout(1280.0, 720.0, 0, false).buttons().is_empty());
        assert_eq!(layout(1280.0, 720.0, ALL, false).buttons().len(), 13);
    }

    #[test]
    fn buttons_stay_inside_the_window_and_never_overlap() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            for (b, r) in l.buttons() {
                assert!(
                    r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w && r.y + r.h <= h,
                    "{b:?} {r:?} outside {w}x{h}"
                );
                assert!(r.w > 0.0 && r.h > 0.0, "{b:?} is empty in {w}x{h}");
            }
            for (i, (a, ra)) in l.buttons().iter().enumerate() {
                for (b, rb) in &l.buttons()[i + 1..] {
                    assert!(!overlaps(*ra, *rb), "{a:?} overlaps {b:?} in {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn the_d_pad_sits_bottom_left_and_the_face_buttons_bottom_right() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            for a in [ACTION_LEFT, ACTION_RIGHT, ACTION_UP, ACTION_DOWN] {
                let (x, y) = centre(rect_of(&l, a));
                assert!(x < w / 2.0 && y > h / 2.0, "action {a} in {w}x{h}");
            }
            for a in [ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4] {
                let (x, y) = centre(rect_of(&l, a));
                assert!(x > w / 2.0 && y > h / 2.0, "action {a} in {w}x{h}");
            }
            let (lx, ly) = centre(rect_of(&l, ACTION_LEFT));
            let (rx, ry) = centre(rect_of(&l, ACTION_RIGHT));
            let (ux, uy) = centre(rect_of(&l, ACTION_UP));
            let (dx, dy) = centre(rect_of(&l, ACTION_DOWN));
            assert!(lx < ux && ux < rx && ly == ry, "d-pad row in {w}x{h}");
            assert!(uy < ly && ly < dy && ux == dx, "d-pad column in {w}x{h}");
        }
    }

    /// BTN1 south, BTN2 east, BTN3 north and BTN4 west, like the face
    /// buttons of a gamepad.
    #[test]
    fn the_face_buttons_form_a_diamond() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            let (sx, sy) = centre(rect_of(&l, ACTION_BTN1));
            let (ex, ey) = centre(rect_of(&l, ACTION_BTN2));
            let (nx, ny) = centre(rect_of(&l, ACTION_BTN3));
            let (wx, wy) = centre(rect_of(&l, ACTION_BTN4));
            assert!(sx == nx && ey == wy, "diamond axes in {w}x{h}");
            assert!(wx < sx && sx < ex, "diamond row in {w}x{h}");
            assert!(ny < ey && ey < sy, "diamond column in {w}x{h}");
            assert!(
                ((sy + ny) / 2.0 - ey).abs() < 0.01 && ((wx + ex) / 2.0 - sx).abs() < 0.01,
                "diamond not centred in {w}x{h}"
            );
        }
    }

    /// L1 and R1 in the top corners, L2 and R2 just inside them.
    #[test]
    fn the_shoulder_buttons_sit_in_the_top_corners() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            let [l1, l2, r1, r2] =
                [ACTION_L1, ACTION_L2, ACTION_R1, ACTION_R2].map(|a| rect_of(&l, a));
            for r in [l1, l2, r1, r2] {
                assert!(centre(r).1 < h / 2.0, "{r:?} not at the top of {w}x{h}");
            }
            assert!(
                centre(l1).0 < centre(l2).0 && centre(l2).0 < w / 2.0,
                "left shoulders in {w}x{h}"
            );
            assert!(
                w / 2.0 < centre(r2).0 && centre(r2).0 < centre(r1).0,
                "right shoulders in {w}x{h}"
            );
            for (b, r) in l.buttons() {
                // BTN2 and the d-pad share the corner buttons' margins.
                assert!(r.x >= l1.x - 0.01, "{b:?} left of L1 in {w}x{h}");
                assert!(
                    r.x + r.w <= r1.x + r1.w + 0.01,
                    "{b:?} right of R1 in {w}x{h}"
                );
                assert!(
                    r.y >= l1.y && r.y >= r1.y,
                    "{b:?} above the shoulders in {w}x{h}"
                );
            }
            assert_eq!(l1.y, r1.y);
            assert_eq!(l2.y, r2.y);
        }
    }

    /// SELECT sits beside the pause button, on its row, and keeps its
    /// place without the pause menu.
    #[test]
    fn select_sits_next_to_the_pause_button() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            let select = rect_of(&l, ACTION_SELECT);
            let pause = pause_rect(&l).expect("pause button");
            assert_eq!(centre(select).1, centre(pause).1, "row in {w}x{h}");
            let apart = (pause.x - (select.x + select.w)).max(select.x - (pause.x + pause.w));
            assert!(
                apart >= 0.0 && apart < pause.w / 2.0,
                "SELECT {select:?} not beside pause {pause:?} in {w}x{h}"
            );
            let no_pause = layout(w, h, ALL, false);
            assert_eq!(rect_of(&no_pause, ACTION_SELECT), select);
        }
    }

    /// Every button's centre hit-tests to that button, in every window.
    #[test]
    fn every_button_is_found_at_its_centre() {
        for (w, h) in WINDOWS {
            let l = layout(w, h, ALL, true);
            for (b, r) in l.buttons() {
                assert_eq!(l.button_at(centre(*r)), Some(*b), "{b:?} in {w}x{h}");
            }
        }
    }

    /// The same short side gives the same button size, whatever the
    /// orientation, and a bigger short side gives bigger buttons.
    #[test]
    fn button_size_follows_the_short_side() {
        let portrait = rect_of(&layout(390.0, 844.0, ALL, true), ACTION_BTN1);
        let landscape = rect_of(&layout(844.0, 390.0, ALL, true), ACTION_BTN1);
        let wide = rect_of(&layout(2000.0, 390.0, ALL, true), ACTION_BTN1);
        assert_eq!((portrait.w, portrait.h), (landscape.w, landscape.h));
        assert_eq!((portrait.w, portrait.h), (wide.w, wide.h));
        let tablet = rect_of(&layout(1024.0, 768.0, ALL, true), ACTION_BTN1);
        assert!(tablet.w > portrait.w);
    }

    /// Leaving a button out doesn't move the others.
    #[test]
    fn the_layout_is_fixed_whichever_buttons_are_listed() {
        let all = layout(844.0, 390.0, ALL, true);
        let some = layout(
            844.0,
            390.0,
            action_bit(ACTION_UP) | action_bit(ACTION_BTN3),
            true,
        );
        assert_eq!(rect_of(&some, ACTION_UP), rect_of(&all, ACTION_UP));
        assert_eq!(rect_of(&some, ACTION_BTN3), rect_of(&all, ACTION_BTN3));
    }

    #[test]
    fn button_at_finds_the_button_under_a_point() {
        let l = layout(1280.0, 720.0, ALL, true);
        let btn1 = rect_of(&l, ACTION_BTN1);
        assert_eq!(
            l.button_at(centre(btn1)),
            Some(OverlayButton::Action(ACTION_BTN1))
        );
        assert_eq!(l.button_at((640.0, 360.0)), None);
    }

    /// Drives the real finger tracker into the overlay, one frame per
    /// call, with fingers as `(raylib id, window position)`.
    struct Rig {
        tracker: FingerTracker,
        overlay: TouchOverlay,
        layout: Layout,
        /// Whether the pause menu is open, passed to every update.
        menu_open: bool,
    }

    impl Rig {
        fn new(buttons: u32) -> Self {
            let overlay = TouchOverlay::new(buttons, true);
            let layout = overlay.layout(1280.0, 720.0);
            Self {
                tracker: FingerTracker::new(),
                overlay,
                layout,
                menu_open: false,
            }
        }

        /// A visible overlay: one tap elsewhere has revealed it.
        fn revealed(buttons: u32) -> Self {
            let mut rig = Self::new(buttons);
            rig.frame(&[(99, NOWHERE)]);
            rig.frame(&[]);
            rig.frame(&[]);
            assert!(rig.overlay.visible());
            rig
        }

        fn at(&self, action: u32) -> (f32, f32) {
            centre(rect_of(&self.layout, action))
        }

        fn frame(&mut self, fingers: &[(i32, (f32, f32))]) -> OverlayPresses {
            let raw: Vec<RawTouch> = fingers
                .iter()
                .map(|&(id, (x, y))| RawTouch { id, x, y })
                .collect();
            let touches = self.tracker.update(&raw);
            self.overlay.update(&self.layout, &touches, self.menu_open)
        }
    }

    /// Middle of the 1280x720 window: no button there.
    const NOWHERE: (f32, f32) = (640.0, 360.0);

    #[test]
    fn the_overlay_is_hidden_until_the_first_touch_then_stays() {
        let mut rig = Rig::new(ALL);
        assert!(!rig.overlay.visible());
        rig.frame(&[]);
        assert!(!rig.overlay.visible());
        // The revealing finger lands on BTN1, unseen: an ordinary touch.
        let btn1 = rig.at(ACTION_BTN1);
        let p = rig.frame(&[(1, btn1)]);
        assert!(rig.overlay.visible());
        assert_eq!(p, OverlayPresses::default());
        rig.frame(&[]);
        rig.frame(&[]);
        assert!(rig.overlay.visible());
        let p = rig.frame(&[(2, btn1)]);
        assert_eq!(p.pressed, action_bit(ACTION_BTN1));
    }

    /// The player sees the buttons, so even the first touch presses one.
    #[test]
    fn the_first_touch_presses_a_button_shown_from_the_first_frame() {
        let mut rig = Rig::new(ALL);
        rig.overlay = rig.overlay.shown_from_first_frame();
        let btn1 = rig.at(ACTION_BTN1);
        let p = rig.frame(&[(1, btn1)]);
        assert_eq!(p.pressed, action_bit(ACTION_BTN1));
        assert_eq!(p.owned, 1);
    }

    #[test]
    fn with_no_buttons_the_overlay_never_appears() {
        let mut rig = Rig::new(0);
        let p = rig.frame(&[(1, (100.0, 600.0))]);
        assert!(!rig.overlay.visible());
        assert_eq!(p, OverlayPresses::default());
    }

    #[test]
    fn a_finger_on_a_button_presses_holds_and_releases_its_action() {
        let mut rig = Rig::revealed(ALL);
        let btn2 = rig.at(ACTION_BTN2);
        let p = rig.frame(&[(5, btn2)]);
        assert_eq!(
            (p.held, p.pressed, p.released),
            (action_bit(ACTION_BTN2), action_bit(ACTION_BTN2), 0)
        );
        assert_eq!(p.owned, 0b1);
        let p = rig.frame(&[(5, btn2)]);
        assert_eq!(
            (p.held, p.pressed, p.released),
            (action_bit(ACTION_BTN2), 0, 0)
        );
        assert_eq!(p.owned, 0b1);
        // The lift frame: released, and the finger is still owned so
        // its release edge stays out of input.touch.
        let p = rig.frame(&[]);
        assert_eq!(
            (p.held, p.pressed, p.released),
            (0, 0, action_bit(ACTION_BTN2))
        );
        assert_eq!(p.owned, 0b1);
        assert_eq!(rig.frame(&[]), OverlayPresses::default());
    }

    #[test]
    fn a_finger_sliding_across_the_d_pad_changes_the_held_direction() {
        let mut rig = Rig::revealed(ALL);
        let (left, up, right) = (rig.at(ACTION_LEFT), rig.at(ACTION_UP), rig.at(ACTION_RIGHT));
        rig.frame(&[(1, left)]);
        let p = rig.frame(&[(1, up)]);
        assert_eq!(
            (p.held, p.pressed, p.released),
            (
                action_bit(ACTION_UP),
                action_bit(ACTION_UP),
                action_bit(ACTION_LEFT)
            )
        );
        let p = rig.frame(&[(1, right)]);
        assert_eq!(p.held, action_bit(ACTION_RIGHT));
        assert_eq!(p.owned, 0b1);
    }

    #[test]
    fn a_finger_sliding_off_every_button_holds_nothing_but_stays_owned() {
        let mut rig = Rig::revealed(ALL);
        let down = rig.at(ACTION_DOWN);
        rig.frame(&[(1, down)]);
        let p = rig.frame(&[(1, NOWHERE)]);
        assert_eq!((p.held, p.released), (0, action_bit(ACTION_DOWN)));
        assert_eq!(p.owned, 0b1);
        let p = rig.frame(&[(1, NOWHERE)]);
        assert_eq!(p.owned, 0b1);
        // Sliding back on presses again.
        let p = rig.frame(&[(1, down)]);
        assert_eq!(p.pressed, action_bit(ACTION_DOWN));
    }

    #[test]
    fn a_finger_that_lands_outside_is_never_owned() {
        let mut rig = Rig::revealed(ALL);
        let p = rig.frame(&[(1, NOWHERE)]);
        assert_eq!(p, OverlayPresses::default());
        // Even sliding onto a button.
        let btn1 = rig.at(ACTION_BTN1);
        let p = rig.frame(&[(1, btn1)]);
        assert_eq!(p, OverlayPresses::default());
    }

    /// A thumb on the d-pad and a finger on the game: only the d-pad
    /// finger is owned, by its own index.
    #[test]
    fn overlay_and_game_fingers_mix() {
        let mut rig = Rig::revealed(ALL);
        let left = rig.at(ACTION_LEFT);
        rig.frame(&[(1, left)]);
        let p = rig.frame(&[(1, left), (2, NOWHERE)]);
        assert_eq!(p.owned, 0b01);
        assert_eq!(p.held, action_bit(ACTION_LEFT));
        // The d-pad finger lifts; the game finger keeps index 2.
        let p = rig.frame(&[(2, NOWHERE)]);
        assert_eq!(p.owned, 0b01);
        assert_eq!(p.released, action_bit(ACTION_LEFT));
        let p = rig.frame(&[(2, NOWHERE), (3, left)]);
        assert_eq!(p.owned, 0b01, "the new d-pad finger takes index 1");
    }

    /// The pause button reports a press on the frame a finger lands on
    /// it, sets no action bit, and owns the finger so the game never
    /// sees it.
    #[test]
    fn the_pause_button_reports_a_press_and_sets_no_action_bit() {
        let mut rig = Rig::revealed(ALL);
        let pause = centre(pause_rect(&rig.layout).expect("pause button"));
        let p = rig.frame(&[(1, pause)]);
        assert!(p.pause_pressed);
        assert_eq!((p.held, p.pressed, p.released), (0, 0, 0));
        assert_eq!(p.owned, 0b1);
        assert!(rig.overlay.pause_held());
        // Holding it doesn't press again.
        let p = rig.frame(&[(1, pause)]);
        assert!(!p.pause_pressed);
        assert_eq!(p.owned, 0b1);
        let p = rig.frame(&[]);
        assert!(!p.pause_pressed);
        assert!(!rig.overlay.pause_held());
        assert_eq!((p.held, p.pressed, p.released), (0, 0, 0));
    }

    /// Only a finger landing on the pause button toggles the menu; one
    /// sliding onto it from another button doesn't, so a thumb dragged
    /// across the screen can't pause the game by accident.
    #[test]
    fn a_finger_sliding_onto_the_pause_button_does_not_press_it() {
        let mut rig = Rig::revealed(ALL);
        let pause = centre(pause_rect(&rig.layout).expect("pause button"));
        let btn3 = rig.at(ACTION_BTN3);
        rig.frame(&[(1, btn3)]);
        let p = rig.frame(&[(1, pause)]);
        assert!(!p.pause_pressed);
        assert_eq!(p.owned, 0b1);
        let p = rig.frame(&[(1, pause)]);
        assert!(!p.pause_pressed);
    }

    /// A tap on each of the 13 action buttons fires that action alone.
    #[test]
    fn every_action_button_fires_its_action() {
        let mut rig = Rig::revealed(ALL);
        for action in 1..=ACTION_COUNT as u32 {
            let at = rig.at(action);
            let p = rig.frame(&[(action as i32, at)]);
            assert_eq!(
                (p.held, p.pressed),
                (action_bit(action), action_bit(action))
            );
            let p = rig.frame(&[]);
            assert_eq!(p.released, action_bit(action), "action {action}");
            rig.frame(&[]);
        }
    }

    /// Two fingers on one button hold it until the last one lifts.
    #[test]
    fn an_action_stays_held_while_any_owned_finger_is_on_it() {
        let mut rig = Rig::revealed(ALL);
        let btn1 = rig.at(ACTION_BTN1);
        rig.frame(&[(1, btn1)]);
        let p = rig.frame(&[(1, btn1), (2, btn1)]);
        assert_eq!((p.held, p.pressed), (action_bit(ACTION_BTN1), 0));
        let p = rig.frame(&[(2, btn1)]);
        assert_eq!((p.held, p.released), (action_bit(ACTION_BTN1), 0));
        let p = rig.frame(&[]);
        assert_eq!(p.released, action_bit(ACTION_BTN1));
    }

    /// The right touch stick's place in a pair.
    const RIGHT: usize = 1;

    const LEFT_ONLY: TouchSticks = TouchSticks {
        left: true,
        right: false,
    };
    const RIGHT_ONLY: TouchSticks = TouchSticks {
        left: false,
        right: true,
    };
    const BOTH: TouchSticks = TouchSticks {
        left: true,
        right: true,
    };

    /// A visible overlay with the right stick.
    fn stick_rig(buttons: u32) -> Rig {
        sticks_rig(buttons, RIGHT_ONLY)
    }

    fn sticks_rig(buttons: u32, sticks: TouchSticks) -> Rig {
        let mut rig = Rig {
            overlay: TouchOverlay::new(buttons, true).with_sticks(sticks),
            ..Rig::new(buttons)
        };
        rig.layout = rig.overlay.layout(1280.0, 720.0);
        rig.frame(&[(99, NOWHERE)]);
        rig.frame(&[]);
        rig.frame(&[]);
        assert!(rig.overlay.visible());
        rig
    }

    /// The stick's radius in the 1280x720 rig: 0.12 of the short side.
    const RADIUS: f32 = 720.0 * 0.12;

    /// Inside the stick zone, clear of every button.
    const IN_ZONE: (f32, f32) = (900.0, 300.0);

    fn approx_eq(a: Option<(f32, f32)>, b: (f32, f32)) -> bool {
        a.is_some_and(|a| (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4)
    }

    /// Each stick's zone is its half of the window, and only an overlay
    /// with that stick has one.
    #[test]
    fn a_stick_zone_is_its_half_of_the_window() {
        for (w, h) in WINDOWS {
            let half = |x| Rect {
                x,
                y: 0.0,
                w: w / 2.0,
                h,
            };
            for (sticks, want) in [
                (TouchSticks::default(), [None, None]),
                (LEFT_ONLY, [Some(half(0.0)), None]),
                (RIGHT_ONLY, [None, Some(half(w / 2.0))]),
                (BOTH, [Some(half(0.0)), Some(half(w / 2.0))]),
            ] {
                let l = TouchOverlay::new(ALL, true)
                    .with_sticks(sticks)
                    .layout(w, h);
                assert_eq!(l.stick_zones, want, "{sticks:?} in {w}x{h}");
            }
        }
    }

    /// A finger landing in the zone becomes the stick's centre; the
    /// drag from there reads through the pad's radial deadzone, capped
    /// at length 1 one radius out.
    #[test]
    fn a_finger_in_the_stick_zone_drives_the_stick_from_where_it_landed() {
        let mut rig = stick_rig(0);
        let (x, y) = IN_ZONE;
        let p = rig.frame(&[(1, IN_ZONE)]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        assert_eq!(p.owned, 0b1);
        // Inside the deadzone (0.3 of the radius).
        let p = rig.frame(&[(1, (x + RADIUS * 0.2, y))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        // Half a radius right: (0.5 - 0.3) / 0.7 of full tilt.
        let p = rig.frame(&[(1, (x + RADIUS * 0.5, y))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.2 / 0.7, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        // One radius up, and twice that: full tilt either way.
        let p = rig.frame(&[(1, (x, y - RADIUS))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, -1.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        let p = rig.frame(&[(1, (x, y - 2.0 * RADIUS))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, -1.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        assert_eq!((p.held, p.owned), (0, 0b1));
        // The lift frame: the stick rests and the finger stays hidden.
        let p = rig.frame(&[]);
        assert_eq!((p.sticks[RIGHT], p.owned), (None, 0b1));
        assert_eq!(rig.frame(&[]), OverlayPresses::default());
    }

    /// Dragging past the radius clamps without moving the centre: back
    /// at one radius it still reads full tilt, and back where it landed
    /// it rests.
    #[test]
    fn dragging_past_the_radius_keeps_the_centre_where_the_finger_landed() {
        let mut rig = stick_rig(0);
        let (x, y) = IN_ZONE;
        rig.frame(&[(1, IN_ZONE)]);
        let p = rig.frame(&[(1, (x + 2.0 * RADIUS, y))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (1.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        let p = rig.frame(&[(1, (x + RADIUS, y))]);
        assert!(
            approx_eq(p.sticks[RIGHT], (1.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        let p = rig.frame(&[(1, IN_ZONE)]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
    }

    /// Buttons win over the zone where they sit in it, and a stick
    /// finger sliding over a button doesn't press it.
    #[test]
    fn buttons_in_the_stick_zone_stay_buttons() {
        let mut rig = stick_rig(ALL);
        let btn2 = rig.at(ACTION_BTN2);
        let p = rig.frame(&[(1, btn2)]);
        assert_eq!(
            (p.pressed, p.sticks[RIGHT]),
            (action_bit(ACTION_BTN2), None)
        );
        rig.frame(&[]);
        rig.frame(&[]);
        rig.frame(&[(2, IN_ZONE)]);
        let p = rig.frame(&[(2, btn2)]);
        assert_eq!(p.held, 0);
        assert!(p.sticks[RIGHT].is_some());
    }

    /// One finger drives the stick; another landing in the zone meanwhile
    /// is an ordinary touch, as is one landing outside it.
    #[test]
    fn only_one_finger_drives_the_stick() {
        let mut rig = stick_rig(0);
        rig.frame(&[(1, IN_ZONE)]);
        let p = rig.frame(&[(1, IN_ZONE), (2, (IN_ZONE.0 + 100.0, IN_ZONE.1))]);
        assert_eq!(p.owned, 0b01);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
        rig.frame(&[]);
        rig.frame(&[]);
        let p = rig.frame(&[(3, (200.0, 300.0))]);
        assert_eq!(p, OverlayPresses::default());
    }

    /// A new finger taking the lifted stick finger's index on the next
    /// frame grabs the stick afresh, centred where it lands.
    #[test]
    fn a_new_finger_on_a_reused_index_recentres_the_stick() {
        let mut rig = stick_rig(0);
        rig.frame(&[(1, IN_ZONE)]);
        rig.frame(&[(1, (IN_ZONE.0 + RADIUS, IN_ZONE.1))]);
        rig.frame(&[]);
        let elsewhere = (IN_ZONE.0 + 150.0, IN_ZONE.1 + 50.0);
        let p = rig.frame(&[(2, elsewhere)]);
        assert_eq!(p.owned, 0b1);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
    }

    /// With the pause menu open, a finger landing in the zone doesn't
    /// start the stick, and the game still sees it.
    #[test]
    fn the_stick_does_not_start_while_the_pause_menu_is_open() {
        let mut rig = stick_rig(0);
        rig.menu_open = true;
        let p = rig.frame(&[(1, IN_ZONE)]);
        assert_eq!(p, OverlayPresses::default());
        let p = rig.frame(&[(1, (IN_ZONE.0 + RADIUS, IN_ZONE.1))]);
        assert_eq!(p, OverlayPresses::default());
    }

    /// A stick held as the menu opens rests while it's open, and its
    /// finger stays swallowed after it closes, until it lifts.
    #[test]
    fn a_stick_finger_held_across_the_pause_menu_stays_swallowed_until_it_lifts() {
        let mut rig = stick_rig(ALL);
        let right = (IN_ZONE.0 + RADIUS, IN_ZONE.1);
        rig.frame(&[(1, IN_ZONE)]);
        assert!(approx_eq(
            rig.frame(&[(1, right)]).sticks[RIGHT],
            (1.0, 0.0)
        ));
        rig.menu_open = true;
        let p = rig.frame(&[(1, right)]);
        assert_eq!((p.sticks[RIGHT], p.owned), (None, 0b1));
        rig.menu_open = false;
        let p = rig.frame(&[(1, right)]);
        assert_eq!((p.sticks[RIGHT], p.owned), (None, 0b1));
        let p = rig.frame(&[(1, rig.at(ACTION_BTN2))]);
        assert_eq!((p.sticks[RIGHT], p.owned, p.held), (None, 0b1, 0));
        // Lifted, a fresh landing starts the stick again.
        rig.frame(&[]);
        rig.frame(&[]);
        let p = rig.frame(&[(2, IN_ZONE)]);
        assert!(
            approx_eq(p.sticks[RIGHT], (0.0, 0.0)),
            "{:?}",
            p.sticks[RIGHT]
        );
    }

    /// The stick alone makes an overlay, pause button included.
    #[test]
    fn a_stick_without_buttons_still_has_the_pause_button() {
        let overlay = TouchOverlay::new(0, true).with_sticks(RIGHT_ONLY);
        assert!(pause_rect(&overlay.layout(844.0, 390.0)).is_some());
        assert!(overlay.shown_from_first_frame().visible());
        let no_pause = TouchOverlay::new(0, false).with_sticks(RIGHT_ONLY);
        assert!(pause_rect(&no_pause.layout(844.0, 390.0)).is_none());
    }

    /// In the left stick's zone, clear of every button.
    const IN_LEFT_ZONE: (f32, f32) = (250.0, 450.0);

    /// `IN_LEFT_ZONE`, dragged by `x, y` radii.
    fn left_dragged(x: f32, y: f32) -> (f32, f32) {
        (IN_LEFT_ZONE.0 + x * RADIUS, IN_LEFT_ZONE.1 + y * RADIUS)
    }

    /// Half a radius to the right is a gentle turn, and holds RIGHT as a
    /// gamepad's stick would: pressed once, released as it goes back.
    #[test]
    fn the_left_stick_moves_and_holds_the_directions() {
        let right = action_bit(ACTION_RIGHT);
        let mut rig = sticks_rig(0, LEFT_ONLY);
        let p = rig.frame(&[(1, IN_LEFT_ZONE)]);
        assert!(approx_eq(p.sticks[LEFT], (0.0, 0.0)), "{:?}", p.sticks);
        assert_eq!((p.held, p.owned), (0, 0b1));
        let p = rig.frame(&[(1, left_dragged(0.5, 0.0))]);
        assert!(approx_eq(p.sticks[LEFT], (0.285714, 0.0)), "{:?}", p.sticks);
        assert_eq!((p.held, p.pressed, p.released), (right, right, 0));
        let p = rig.frame(&[(1, left_dragged(0.9, 0.0))]);
        assert_eq!((p.held, p.pressed, p.released), (right, 0, 0));
        let p = rig.frame(&[(1, left_dragged(0.1, 0.0))]);
        assert_eq!((p.held, p.pressed, p.released), (0, 0, right));
        rig.frame(&[(1, left_dragged(0.0, -1.0))]);
        let p = rig.frame(&[]);
        assert_eq!((p.sticks, p.released), ([None; 2], action_bit(ACTION_UP)));
    }

    #[test]
    fn the_left_stick_holds_two_directions_on_a_diagonal() {
        let mut rig = sticks_rig(0, LEFT_ONLY);
        rig.frame(&[(1, IN_LEFT_ZONE)]);
        let p = rig.frame(&[(1, left_dragged(-1.0, 1.0))]);
        assert_eq!(p.held, action_bit(ACTION_LEFT) | action_bit(ACTION_DOWN));
    }

    /// Far past the edge, a drag that is nearly level is still level: the
    /// tilt ends at the ring before the directions are read.
    #[test]
    fn a_long_level_drag_does_not_hold_up_or_down() {
        let mut rig = sticks_rig(0, LEFT_ONLY);
        rig.frame(&[(1, IN_LEFT_ZONE)]);
        let p = rig.frame(&[(1, left_dragged(4.0, 0.6))]);
        assert_eq!(p.held, action_bit(ACTION_RIGHT));
    }

    #[test]
    fn the_left_stick_replaces_the_d_pad_and_keeps_the_other_buttons() {
        for sticks in [LEFT_ONLY, BOTH] {
            let l = TouchOverlay::new(ALL, true)
                .with_sticks(sticks)
                .layout(844.0, 390.0);
            assert_eq!(actions_of(&l).len(), 9);
            assert_eq!(l.button_at(l.stick_rest), None);
            assert!(pause_rect(&l).is_some());
        }
        let l = TouchOverlay::new(ALL, true)
            .with_sticks(RIGHT_ONLY)
            .layout(844.0, 390.0);
        assert_eq!(actions_of(&l).len(), 13);
        // Without any button left, the pause button stays.
        let only_arrows = TouchOverlay::new(DIRECTIONS, true).with_sticks(LEFT_ONLY);
        assert!(pause_rect(&only_arrows.layout(844.0, 390.0)).is_some());
    }

    #[test]
    fn the_overlay_has_menu_buttons_unless_the_left_stick_replaces_the_d_pad() {
        let overlay = |buttons, sticks| TouchOverlay::new(buttons, true).with_sticks(sticks);
        assert!(overlay(ALL, RIGHT_ONLY).has_menu_buttons());
        assert!(!overlay(ALL, LEFT_ONLY).has_menu_buttons());
        assert!(!overlay(action_bit(ACTION_BTN1), RIGHT_ONLY).has_menu_buttons());
    }

    /// A twin-stick game: a finger on each stick, and one on a button.
    #[test]
    fn both_sticks_and_a_button_each_have_their_finger() {
        let mut rig = sticks_rig(ALL, BOTH);
        let l1 = rig.at(ACTION_L1);
        rig.frame(&[(1, IN_LEFT_ZONE), (2, IN_ZONE), (3, l1)]);
        let p = rig.frame(&[
            (1, left_dragged(0.0, 1.0)),
            (2, (IN_ZONE.0 - RADIUS, IN_ZONE.1)),
            (3, l1),
        ]);
        assert!(approx_eq(p.sticks[LEFT], (0.0, 1.0)), "{:?}", p.sticks);
        assert!(approx_eq(p.sticks[RIGHT], (-1.0, 0.0)), "{:?}", p.sticks);
        assert_eq!(p.held, action_bit(ACTION_DOWN) | action_bit(ACTION_L1));
        assert_eq!(p.owned, 0b111);
        // One lifts, and the other goes on.
        let p = rig.frame(&[(2, IN_ZONE)]);
        assert_eq!(p.sticks[LEFT], None);
        assert!(p.sticks[RIGHT].is_some());
    }

    /// A stick finger that crosses the middle keeps its own stick.
    #[test]
    fn a_left_stick_finger_in_the_right_half_stays_on_the_left_stick() {
        let mut rig = sticks_rig(0, BOTH);
        rig.frame(&[(1, IN_LEFT_ZONE)]);
        let p = rig.frame(&[(1, IN_ZONE)]);
        assert!(p.sticks[LEFT].is_some());
        assert_eq!(p.sticks[RIGHT], None);
    }

    #[test]
    fn the_pause_menu_makes_the_left_stick_let_go_of_its_directions() {
        let mut rig = sticks_rig(0, LEFT_ONLY);
        rig.frame(&[(1, IN_LEFT_ZONE)]);
        rig.frame(&[(1, left_dragged(1.0, 0.0))]);
        rig.menu_open = true;
        let p = rig.frame(&[(1, left_dragged(1.0, 0.0))]);
        assert_eq!((p.sticks, p.held, p.owned), ([None; 2], 0, 0b1));
        rig.menu_open = false;
        let p = rig.frame(&[(1, left_dragged(1.0, 0.0))]);
        assert_eq!((p.sticks, p.held, p.owned), ([None; 2], 0, 0b1));
    }

    #[test]
    fn the_left_stick_shows_at_rest_until_a_finger_or_the_menu_takes_over() {
        let mut rig = sticks_rig(0, LEFT_ONLY);
        assert!(rig.overlay.shows_resting_stick());
        rig.frame(&[(1, IN_LEFT_ZONE)]);
        assert!(!rig.overlay.shows_resting_stick());
        rig.frame(&[]);
        assert!(rig.overlay.shows_resting_stick());
        rig.menu_open = true;
        rig.frame(&[]);
        assert!(!rig.overlay.shows_resting_stick());
        assert!(!stick_rig(ALL).overlay.shows_resting_stick());
    }

    /// The web's synthesised mouse follows the first finger down on an
    /// empty screen. Only that finger being owned hides the mouse.
    #[test]
    fn the_overlay_owns_the_mouse_only_through_the_first_finger() {
        let mut rig = Rig::revealed(ALL);
        let btn1 = rig.at(ACTION_BTN1);
        assert!(rig.frame(&[(1, btn1)]).owns_mouse);
        assert!(rig.frame(&[(1, btn1), (2, NOWHERE)]).owns_mouse);
        // Lift frame still hides the mouse release.
        assert!(rig.frame(&[(2, NOWHERE)]).owns_mouse);
        assert!(!rig.frame(&[(2, NOWHERE)]).owns_mouse);
        // A button finger joining a game finger isn't the mouse.
        assert!(!rig.frame(&[(2, NOWHERE), (3, btn1)]).owns_mouse);
        rig.frame(&[]);
        rig.frame(&[]);
        // Outside first finger: the mouse belongs to the game.
        assert!(!rig.frame(&[(4, NOWHERE)]).owns_mouse);
    }
}

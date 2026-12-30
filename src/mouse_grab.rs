//! The **mouse grab** (`input.set_mouse_grabbed`): keeps the mouse inside
//! the game view while the game is played. It also tells how far the mouse
//! moved (`input.mouse_delta`), held or free.
//!
//! The OS or the browser stops reporting where a held mouse is, only how
//! far it moved, so [`MouseGrab`] keeps the position itself, in game pixels,
//! and stops it at the sides of the view. The session decides each frame
//! whether the mouse may be held ([`MouseGrab::update`]) and replaces the
//! sampled position with [`MouseGrab::position`].
//!
//! [`MouseGrab::delta`] is the movement itself, which the sides don't stop.
//! It leaves out what isn't the player's hand: the mouse being taken or let
//! go, a pause, a finger, a new window size.

use crate::config::Resolution;
use sola_raylib::prelude::*;

pub struct MouseGrab {
    held: bool,
    /// Where the grabbed mouse is, in game pixels. Kept while the game
    /// isn't being played, so its aim is where it was on return.
    at: Option<(f32, f32)>,
    /// The real mouse when the game was last not being played. Until it
    /// moves from there, the browser may still give the mouse back.
    left_at: (i32, i32),
    /// How far the player moved the mouse this frame, in game pixels.
    delta: (f32, f32),
    /// Whether the game was being played in the last frame.
    was_playing: bool,
    /// The window's size in the last frame.
    window: (i32, i32),
    /// The free mouse's last known place can't be trusted, so its next
    /// movement is a jump: it was never seen, a finger moved it, or the
    /// window changed under it.
    lost: bool,
    /// The mouse was let go in the last frame: raylib may still say it's in
    /// the middle of the window.
    let_go: bool,
    /// Where it was let go, in window pixels.
    let_go_at: Vector2,
}

impl Default for MouseGrab {
    fn default() -> Self {
        Self {
            held: false,
            at: None,
            left_at: (0, 0),
            delta: (0.0, 0.0),
            was_playing: false,
            window: (0, 0),
            lost: true,
            let_go: false,
            let_go_at: Vector2::zero(),
        }
    }
}

/// Who the mouse belongs to this frame.
#[derive(Copy, Clone)]
pub struct GrabRequest {
    /// The game asked for it.
    pub asked: bool,
    /// The game is being played: no pause menu, no error, window in front.
    pub playing: bool,
}

/// The part of a frame the grab reads: how the game is drawn onto the
/// window, and the mouse position sampled for this frame.
#[derive(Copy, Clone)]
pub struct GrabFrame {
    pub res: Resolution,
    pub pixel_perfect: bool,
    pub mouse: (i32, i32),
    /// `input.mouse_visible()`: what the cursor goes back to when let go.
    pub cursor_visible: bool,
    /// A finger is on the screen or was just lifted. The browser moves its
    /// mouse to a tap.
    pub touched: bool,
}

impl MouseGrab {
    /// Takes or lets go of the mouse to match `request`, then follows its
    /// movement. On the web the browser has the last word: it only gives
    /// the mouse after a click or a key, and takes it back on Esc.
    pub fn update(&mut self, rl: &mut RaylibHandle, request: GrabRequest, frame: GrabFrame) {
        let (w, h) = (rl.get_screen_width(), rl.get_screen_height());
        let view = crate::render::game_view_transform(w, h, frame.res, frame.pixel_perfect);
        let wanted = request.asked && request.playing;
        let (held, mut moved) = device::follow(rl, wanted, self.held);
        if std::mem::take(&mut self.let_go) && !held {
            device::settle(rl, self.let_go_at);
            moved = Vector2::zero();
        }
        if self.held && !held {
            self.let_go = true;
            self.let_go_at = self.window_point(view);
            device::released(rl, self.let_go_at, frame.cursor_visible);
        }
        let scale = view.0;
        let moved = (moved.x / scale, moved.y / scale);
        self.measure(request, held, moved, (w, h), frame.touched);
        self.advance(request, held, frame.mouse, moved, frame.res);
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// The grabbed mouse's position in whole game pixels, or `None` when
    /// the real one counts.
    pub fn position(&self) -> Option<(i32, i32)> {
        self.at.map(|(x, y)| (x.floor() as i32, y.floor() as i32))
    }

    /// How far the player moved the mouse this frame, in game pixels.
    pub fn delta(&self) -> (f32, f32) {
        self.delta
    }

    /// Whether the player took the mouse back since the last call. Only
    /// the browser lets them, with Esc, and it keeps that press to itself.
    pub fn take_broken(&mut self) -> bool {
        device::take_broken()
    }

    /// Keeps `moved` as this frame's [`MouseGrab::delta`] if it's the
    /// player's hand. Runs before [`MouseGrab::advance`], which records
    /// whether the mouse is held.
    fn measure(
        &mut self,
        request: GrabRequest,
        held: bool,
        moved: (f32, f32),
        window: (i32, i32),
        touched: bool,
    ) {
        let playing = request.playing && self.was_playing;
        self.was_playing = request.playing;
        if window != self.window || touched {
            self.lost = true;
        }
        self.window = window;

        let jumped = self.lost && !held;
        // Not in the first frame: raylib starts the mouse in the middle of
        // the window, which reads as a movement.
        if held || (playing && moved != (0.0, 0.0) && !touched) {
            self.lost = false;
        }
        let counts = playing && held == self.held && !touched && !jumped;
        self.delta = if counts { moved } else { (0.0, 0.0) };
    }

    /// Moves the position by `moved` game pixels, starting from `mouse`
    /// when the mouse is first taken.
    fn advance(
        &mut self,
        request: GrabRequest,
        held: bool,
        mouse: (i32, i32),
        moved: (f32, f32),
        res: Resolution,
    ) {
        self.held = held;
        if !held && request.asked {
            if !request.playing {
                self.left_at = mouse;
                return;
            }
            if self.at.is_some() && self.left_at == mouse {
                return;
            }
        }
        self.at = held.then(|| {
            let (x, y) = self.at.unwrap_or((mouse.0 as f32, mouse.1 as f32));
            (
                (x + moved.0).clamp(0.0, res.w - 1.0),
                (y + moved.1).clamp(0.0, res.h - 1.0),
            )
        });
    }

    fn window_point(&self, (scale, left, top): (f32, f32, f32)) -> Vector2 {
        let (x, y) = self.at.unwrap_or_default();
        Vector2::new(left + x * scale, top + y * scale)
    }
}

#[cfg(desktop)]
mod device {
    use super::*;

    pub fn follow(rl: &mut RaylibHandle, wanted: bool, held: bool) -> (bool, Vector2) {
        if wanted && !held {
            rl.disable_cursor();
        }
        // raylib's DisableCursor centres the mouse; that isn't a movement.
        let moved = if wanted == held {
            rl.get_mouse_delta()
        } else {
            Vector2::zero()
        };
        (wanted, moved)
    }

    /// EnableCursor centres the mouse too, so it is put back where it was
    /// held. It also shows it.
    pub fn released(rl: &mut RaylibHandle, at: Vector2, visible: bool) {
        rl.enable_cursor();
        rl.set_mouse_position(at);
        crate::input::set_mouse_visible(rl, visible);
    }

    /// On X11, raylib then hears of the middle but not of the way back, so
    /// it's told again a frame later. The mouse itself doesn't move.
    pub fn settle(rl: &mut RaylibHandle, at: Vector2) {
        rl.set_mouse_position(at);
    }

    pub fn take_broken() -> bool {
        false
    }
}

#[cfg(web)]
mod device {
    use super::*;

    unsafe extern "C" {
        // Defined by `web/neko_mouse.js` and linked via `--js-library`.
        // Movement, held or free, is a fraction of the canvas's CSS box,
        // since the last read.
        fn neko_mouse_want(wanted: i32);
        fn neko_mouse_held() -> i32;
        fn neko_mouse_take_x() -> f64;
        fn neko_mouse_take_y() -> f64;
        fn neko_mouse_take_broken() -> i32;
    }

    pub fn follow(rl: &mut RaylibHandle, wanted: bool, _held: bool) -> (bool, Vector2) {
        let (w, h) = (rl.get_screen_width(), rl.get_screen_height());
        // SAFETY: plain value calls into the JS library.
        unsafe {
            neko_mouse_want(wanted as i32);
            let moved = Vector2::new(
                (neko_mouse_take_x() * w as f64) as f32,
                (neko_mouse_take_y() * h as f64) as f32,
            );
            (wanted && neko_mouse_held() != 0, moved)
        }
    }

    /// The browser puts its own cursor back where it was taken.
    pub fn released(_rl: &mut RaylibHandle, _at: Vector2, _visible: bool) {}

    pub fn settle(_rl: &mut RaylibHandle, _at: Vector2) {}

    pub fn take_broken() -> bool {
        // SAFETY: a plain value call into the JS library.
        unsafe { neko_mouse_take_broken() != 0 }
    }
}

/// A touch screen has no mouse to hold.
#[cfg(android)]
mod device {
    use super::*;

    pub fn follow(_rl: &mut RaylibHandle, _wanted: bool, _held: bool) -> (bool, Vector2) {
        (false, Vector2::zero())
    }

    pub fn released(_rl: &mut RaylibHandle, _at: Vector2, _visible: bool) {}

    pub fn settle(_rl: &mut RaylibHandle, _at: Vector2) {}

    pub fn take_broken() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RES: Resolution = Resolution { w: 320.0, h: 180.0 };

    const PLAYING: GrabRequest = GrabRequest {
        asked: true,
        playing: true,
    };
    const PAUSED: GrabRequest = GrabRequest {
        asked: true,
        playing: false,
    };
    const NOT_ASKED: GrabRequest = GrabRequest {
        asked: false,
        playing: true,
    };

    fn held_at(x: i32, y: i32) -> MouseGrab {
        let mut grab = MouseGrab::default();
        grab.advance(PLAYING, true, (x, y), (0.0, 0.0), RES);
        grab
    }

    #[test]
    fn a_grabbed_mouse_starts_where_it_was_and_follows_movement() {
        let mut grab = held_at(100, 50);
        assert_eq!(grab.position(), Some((100, 50)));
        grab.advance(PLAYING, true, (0, 0), (12.0, -8.0), RES);
        assert_eq!(grab.position(), Some((112, 42)));
    }

    #[test]
    fn a_grabbed_mouse_stops_at_the_sides_and_comes_straight_back() {
        let mut grab = held_at(300, 10);
        grab.advance(PLAYING, true, (0, 0), (500.0, -500.0), RES);
        assert_eq!(grab.position(), Some((319, 0)));
        grab.advance(PLAYING, true, (0, 0), (-1.0, 1.0), RES);
        assert_eq!(grab.position(), Some((318, 1)));
    }

    #[test]
    fn a_mouse_grabbed_over_the_letterbox_bars_is_brought_into_the_view() {
        assert_eq!(held_at(-40, 200).position(), Some((0, 179)));
    }

    #[test]
    fn slow_movement_on_an_upscaled_window_adds_up() {
        let mut grab = held_at(10, 10);
        for _ in 0..4 {
            grab.advance(PLAYING, true, (0, 0), (0.25, 0.0), RES);
        }
        assert_eq!(grab.position(), Some((11, 10)));
    }

    #[test]
    fn a_pause_lets_go_but_keeps_the_aim_for_the_return() {
        let mut grab = held_at(100, 50);
        grab.advance(PAUSED, false, (7, 7), (0.0, 0.0), RES);
        assert!(!grab.held());
        assert_eq!(grab.position(), Some((100, 50)));
        grab.advance(PLAYING, true, (7, 7), (1.0, 0.0), RES);
        assert_eq!(grab.position(), Some((101, 50)));
    }

    #[test]
    fn the_real_mouse_counts_until_the_browser_agrees() {
        let mut grab = MouseGrab::default();
        grab.advance(PLAYING, false, (7, 7), (0.0, 0.0), RES);
        assert_eq!(grab.position(), None);
    }

    #[test]
    fn the_aim_waits_for_a_browser_that_is_slow_to_give_the_mouse_back() {
        let mut grab = held_at(100, 50);
        grab.advance(PAUSED, false, (7, 7), (0.0, 0.0), RES);
        grab.advance(PLAYING, false, (7, 7), (0.0, 0.0), RES);
        assert_eq!(grab.position(), Some((100, 50)));
        // The player moves the free mouse: it counts now.
        grab.advance(PLAYING, false, (9, 7), (0.0, 0.0), RES);
        assert_eq!(grab.position(), None);
    }

    #[test]
    fn the_real_mouse_counts_again_once_the_game_lets_go() {
        let mut grab = held_at(100, 50);
        grab.advance(NOT_ASKED, false, (7, 7), (0.0, 0.0), RES);
        assert_eq!(grab.position(), None);
    }

    const WINDOW: (i32, i32) = (640, 360);

    /// One frame of an untouched screen at the usual window size.
    fn frame(grab: &mut MouseGrab, request: GrabRequest, held: bool, moved: (f32, f32)) {
        sized_frame(grab, request, held, moved, WINDOW, false);
    }

    fn sized_frame(
        grab: &mut MouseGrab,
        request: GrabRequest,
        held: bool,
        moved: (f32, f32),
        window: (i32, i32),
        touched: bool,
    ) {
        grab.measure(request, held, moved, window, touched);
        grab.advance(request, held, (100, 50), moved, RES);
    }

    /// A free mouse the player already moved over the window.
    fn free_and_seen() -> MouseGrab {
        let mut grab = MouseGrab::default();
        frame(&mut grab, NOT_ASKED, false, (0.0, 0.0));
        frame(&mut grab, NOT_ASKED, false, (3.0, 3.0));
        grab
    }

    fn held_and_playing() -> MouseGrab {
        let mut grab = free_and_seen();
        frame(&mut grab, PLAYING, true, (0.0, 0.0));
        grab
    }

    #[test]
    fn a_held_mouse_at_a_side_still_reports_movement_towards_it() {
        let mut grab = held_and_playing();
        frame(&mut grab, PLAYING, true, (0.0, -500.0));
        assert_eq!(grab.position(), Some((100, 0)));
        frame(&mut grab, PLAYING, true, (0.0, -60.0));
        assert_eq!(grab.position(), Some((100, 0)));
        assert_eq!(grab.delta(), (0.0, -60.0));
    }

    #[test]
    fn movement_keeps_its_fractions_held_and_free() {
        let mut grab = held_and_playing();
        frame(&mut grab, PLAYING, true, (0.25, -0.5));
        assert_eq!(grab.delta(), (0.25, -0.5));
        let mut grab = free_and_seen();
        frame(&mut grab, NOT_ASKED, false, (0.25, -0.5));
        assert_eq!(grab.delta(), (0.25, -0.5));
    }

    #[test]
    fn a_still_mouse_reports_no_movement() {
        let mut grab = free_and_seen();
        frame(&mut grab, NOT_ASKED, false, (5.0, 0.0));
        frame(&mut grab, NOT_ASKED, false, (0.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0));
    }

    #[test]
    fn a_free_mouse_first_seen_over_the_window_has_not_moved() {
        let mut grab = MouseGrab::default();
        frame(&mut grab, NOT_ASKED, false, (160.0, 90.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "raylib's own starting place");
        frame(&mut grab, NOT_ASKED, false, (200.0, 90.0));
        assert_eq!(grab.delta(), (0.0, 0.0));
        frame(&mut grab, NOT_ASKED, false, (2.0, 0.0));
        assert_eq!(grab.delta(), (2.0, 0.0));
    }

    #[test]
    fn taking_and_letting_go_of_the_mouse_is_not_movement() {
        let mut grab = free_and_seen();
        frame(&mut grab, PLAYING, true, (40.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "taken");
        frame(&mut grab, PLAYING, true, (4.0, 0.0));
        assert_eq!(grab.delta(), (4.0, 0.0), "held");
        frame(&mut grab, NOT_ASKED, false, (40.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "let go");
        frame(&mut grab, NOT_ASKED, false, (4.0, 0.0));
        assert_eq!(grab.delta(), (4.0, 0.0), "free");
    }

    #[test]
    fn a_game_not_being_played_gets_no_movement_nor_its_first_frame_back() {
        let not_asked_paused = GrabRequest {
            asked: false,
            playing: false,
        };
        let mut grab = free_and_seen();
        frame(&mut grab, not_asked_paused, false, (9.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "paused");
        frame(&mut grab, NOT_ASKED, false, (9.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "first frame back");
        frame(&mut grab, NOT_ASKED, false, (9.0, 0.0));
        assert_eq!(grab.delta(), (9.0, 0.0), "playing");

        let mut grab = held_and_playing();
        frame(&mut grab, PAUSED, false, (9.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "paused with the mouse held");
        frame(&mut grab, PLAYING, true, (9.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "taken again");
        frame(&mut grab, PLAYING, true, (9.0, 0.0));
        assert_eq!(grab.delta(), (9.0, 0.0), "held again");
    }

    #[test]
    fn a_finger_and_the_jump_after_it_are_not_movement() {
        let mut grab = free_and_seen();
        sized_frame(&mut grab, NOT_ASKED, false, (80.0, 0.0), WINDOW, true);
        assert_eq!(grab.delta(), (0.0, 0.0), "finger down");
        frame(&mut grab, NOT_ASKED, false, (0.0, 0.0));
        frame(&mut grab, NOT_ASKED, false, (-60.0, 0.0));
        assert_eq!(grab.delta(), (0.0, 0.0), "back to the mouse");
        frame(&mut grab, NOT_ASKED, false, (2.0, 0.0));
        assert_eq!(grab.delta(), (2.0, 0.0));
    }

    #[test]
    fn a_new_window_size_is_not_movement() {
        let bigger = (1280, 720);
        let mut grab = free_and_seen();
        sized_frame(&mut grab, NOT_ASKED, false, (0.0, 0.0), bigger, false);
        assert_eq!(grab.delta(), (0.0, 0.0));
        // The window moved under the mouse, which shows at its next move.
        sized_frame(&mut grab, NOT_ASKED, false, (70.0, 0.0), bigger, false);
        assert_eq!(grab.delta(), (0.0, 0.0));
        sized_frame(&mut grab, NOT_ASKED, false, (2.0, 0.0), bigger, false);
        assert_eq!(grab.delta(), (2.0, 0.0));
    }
}

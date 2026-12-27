//! The **mouse grab** (`input.set_mouse_grabbed`): keeps the mouse inside
//! the game view while the game is played.
//!
//! The OS or the browser stops reporting where a held mouse is, only how
//! far it moved, so [`MouseGrab`] keeps the position itself, in game pixels,
//! and stops it at the sides of the view. The session decides each frame
//! whether the mouse may be held ([`MouseGrab::update`]) and replaces the
//! sampled position with [`MouseGrab::position`].

use crate::config::Resolution;
use sola_raylib::prelude::*;

#[derive(Default)]
pub struct MouseGrab {
    held: bool,
    /// Where the grabbed mouse is, in game pixels. Kept while the game
    /// isn't being played, so its aim is where it was on return.
    at: Option<(f32, f32)>,
    /// The real mouse when the game was last not being played. Until it
    /// moves from there, the browser may still give the mouse back.
    left_at: (i32, i32),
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
}

impl MouseGrab {
    /// Takes or lets go of the mouse to match `request`, then follows its
    /// movement. On the web the browser has the last word: it only gives
    /// the mouse after a click or a key, and takes it back on Esc.
    pub fn update(&mut self, rl: &mut RaylibHandle, request: GrabRequest, frame: GrabFrame) {
        let (w, h) = (rl.get_screen_width(), rl.get_screen_height());
        let view = crate::render::game_view_transform(w, h, frame.res, frame.pixel_perfect);
        let wanted = request.asked && request.playing;
        let (held, moved) = device::follow(rl, wanted, self.held);
        if self.held && !held {
            device::released(rl, self.window_point(view), frame.cursor_visible);
        }
        let scale = view.0;
        self.advance(
            request,
            held,
            frame.mouse,
            (moved.x / scale, moved.y / scale),
            frame.res,
        );
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// The grabbed mouse's position in whole game pixels, or `None` when
    /// the real one counts.
    pub fn position(&self) -> Option<(i32, i32)> {
        self.at.map(|(x, y)| (x.floor() as i32, y.floor() as i32))
    }

    /// Whether the player took the mouse back since the last call. Only
    /// the browser lets them, with Esc, and it keeps that press to itself.
    pub fn take_broken(&mut self) -> bool {
        device::take_broken()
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
        let moved = if wanted && held {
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

    pub fn take_broken() -> bool {
        false
    }
}

#[cfg(web)]
mod device {
    use super::*;

    unsafe extern "C" {
        // Defined by `web/neko_mouse.js` and linked via `--js-library`.
        // Movement is a fraction of the canvas's CSS box, since the last read.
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
}

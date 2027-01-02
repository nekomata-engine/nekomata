//! The **interface scale**: how large the engine's own interface is drawn in
//! a game of a given **game resolution**. The **pause menu** and the debug
//! overlay are laid out on a small [`UiScreen`] and drawn in whole steps of
//! it, so their text stays readable up to 3840x2160. This is the one home of
//! the rule.

use crate::config::Resolution;
use sola_raylib::prelude::*;

/// The screen the engine's interface is laid out on.
#[derive(Clone, Copy, Debug)]
pub struct UiScreen {
    /// Game pixels to one pixel of this screen, on both axes.
    pub scale: u32,
    /// This screen's size.
    pub res: Resolution,
}

/// The longest side a game can have and still get the interface at one to
/// one: that of the largest resolution nekomata supported before this rule.
const UNSCALED_SIDE: f32 = 640.0;

/// Whether `game` is over [`UNSCALED_SIDE`] on either side.
pub fn is_large(game: Resolution) -> bool {
    game.w.max(game.h) > UNSCALED_SIDE
}

impl UiScreen {
    /// One to one up to [`UNSCALED_SIDE`] on either side. Above it, the
    /// largest whole step that leaves the interface as much room as a
    /// 320x180 game has, in either orientation.
    pub fn of(game: Resolution) -> Self {
        let (long, short) = (game.w.max(game.h), game.w.min(game.h));
        let room = Resolution::DEFAULT;
        let scale = if is_large(game) {
            (long / room.w).min(short / room.h).floor().max(1.0)
        } else {
            1.0
        };
        Self {
            scale: scale as u32,
            // Whole pixels, so that what is laid out from the right or the
            // bottom edge stays on them.
            res: if scale > 1.0 {
                Resolution {
                    w: (game.w / scale).floor(),
                    h: (game.h / scale).floor(),
                }
            } else {
                game
            },
        }
    }

    /// Whether the interface is drawn larger than one to one.
    pub fn is_scaled(self) -> bool {
        self.scale > 1
    }

    /// A height in the game as a height on this screen.
    pub fn y_from_game(self, y: f32) -> f32 {
        y / self.scale as f32
    }

    /// Window pixels to one font pixel in a message drawn over the window,
    /// such as a script error, where the game is drawn at `view_scale`.
    /// Messages are long, so their text is half as large as the interface's,
    /// but never below 2: that is their size over a game at one to one, in
    /// every window. On Android they are as large as the interface, as they
    /// are in a small game, whose window the system enlarges.
    pub fn message_scale(self, view_scale: f32) -> u32 {
        const SMALLEST: u32 = 2;
        if !self.is_scaled() {
            return SMALLEST;
        }
        let share = if cfg!(android) { 1.0 } else { 0.5 };
        let scale = self.scale as f32 * view_scale * share;
        // A window a pixel short of a whole step still gets that step.
        ((scale + crate::render::PIXEL_PERFECT_EPSILON) as u32).max(SMALLEST)
    }

    /// Drawing in this screen's pixels on the game's render target, until
    /// the handle is dropped.
    pub fn begin<D: RaylibDraw>(self, d: &mut D) -> RaylibMode2D<'_, D> {
        d.begin_mode2D(Camera2D {
            zoom: self.scale as f32,
            ..Camera2D::default()
        })
    }
}

#[cfg(test)]
/// The resolutions that tests of the interface's layout go through, turned
/// too.
pub const HIGH_RESOLUTIONS: [(f32, f32); 3] = [(1280.0, 720.0), (1920.0, 1080.0), (3840.0, 2160.0)];

#[cfg(test)]
mod tests {
    use super::*;

    /// The scale and the size of the interface's screen in a `w` x `h` game.
    fn screen(w: f32, h: f32) -> (u32, f32, f32) {
        let ui = UiScreen::of(Resolution { w, h });
        (ui.scale, ui.res.w, ui.res.h)
    }

    #[test]
    fn a_small_game_keeps_the_interface_at_one_to_one() {
        for (w, h) in [
            (320.0, 180.0),
            (640.0, 360.0),
            (640.0, 480.0),
            (640.0, 640.0),
            (128.0, 128.0),
        ] {
            assert_eq!(screen(w, h), (1, w, h));
            assert_eq!(screen(h, w), (1, h, w));
        }
    }

    #[test]
    fn a_large_game_has_the_interface_of_a_320x180_one() {
        for ((w, h), scale) in HIGH_RESOLUTIONS.into_iter().zip([4, 6, 12]) {
            assert_eq!(screen(w, h), (scale, 320.0, 180.0));
            assert_eq!(screen(h, w), (scale, 180.0, 320.0));
        }
    }

    #[test]
    fn a_size_between_the_steps_takes_the_one_below_and_whole_pixels() {
        assert_eq!(screen(1366.0, 768.0), (4, 341.0, 192.0));
        assert_eq!(screen(800.0, 600.0), (2, 400.0, 300.0));
        assert_eq!(screen(1080.0, 1080.0), (3, 360.0, 360.0));
        assert_eq!(screen(1000.0, 100.0), (1, 1000.0, 100.0));
    }

    fn message_scale(w: f32, h: f32, view_scale: f32) -> u32 {
        UiScreen::of(Resolution { w, h }).message_scale(view_scale)
    }

    #[test]
    fn a_small_games_messages_keep_their_size_in_every_window() {
        for view_scale in [1.0, 2.5, 4.0, 12.0] {
            assert_eq!(message_scale(320.0, 180.0, view_scale), 2);
            assert_eq!(message_scale(640.0, 360.0, view_scale), 2);
        }
    }

    /// A 320x180 game opens at 4x on a 1080p display, where its messages
    /// have 360 font pixels from top to bottom.
    #[test]
    fn a_large_games_messages_take_as_much_of_the_window_as_a_small_ones() {
        for ((w, h), scale) in HIGH_RESOLUTIONS.into_iter().zip([2, 3, 6]) {
            assert_eq!(message_scale(w, h, 1.0), scale, "{w}x{h}");
            assert_eq!(message_scale(h, w, 1.0), scale, "{h}x{w}");
        }
        assert_eq!(message_scale(3840.0, 2160.0, 0.5), 3, "in a 1080p window");
        assert_eq!(message_scale(1280.0, 720.0, 3.0), 6, "in a 4K window");
        assert_eq!(message_scale(1920.0, 1080.0, 0.3), 2, "in a small window");
    }
}

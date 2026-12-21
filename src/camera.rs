//! The **Camera**: the whole-pixel world position drawn at the render
//! target's top-left, set by `gfx.camera` (ADR 0019). The session holds
//! one, resets it at the start of every `_draw`, and draws the game
//! through one translation by its negated offset. This module is only
//! the state; it knows nothing of raylib, so it is tested without a
//! window.

/// The Camera's current offset, in whole game-space pixels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Camera {
    x: i32,
    y: i32,
}

impl Camera {
    /// The current offset: what a drawing coordinate is shifted by.
    pub fn offset(&self) -> (i32, i32) {
        (self.x, self.y)
    }

    /// Moves the Camera to `(x, y)`, rounded to the nearest whole pixel,
    /// and returns the previous offset. Halves round away from zero;
    /// NaN lands on 0 and out-of-range values saturate.
    pub fn set(&mut self, x: f64, y: f64) -> (i32, i32) {
        let prev = self.offset();
        self.x = x.round() as i32;
        self.y = y.round() as i32;
        prev
    }

    /// `gfx.camera(x?, y?)`: moves the Camera to `(x, y)` when both are
    /// given, otherwise puts it back at the origin, and returns the
    /// previous offset. `gfx_camera_binding` lets only both or neither
    /// through.
    pub fn apply(&mut self, x: Option<f64>, y: Option<f64>) -> (i32, i32) {
        match (x, y) {
            (Some(x), Some(y)) => self.set(x, y),
            _ => self.reset(),
        }
    }

    /// Puts the Camera back at the origin and returns the previous
    /// offset: the start of every `_draw`, and `gfx.camera()`.
    pub fn reset(&mut self) -> (i32, i32) {
        std::mem::take(self).offset()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_camera_starts_at_the_origin() {
        assert_eq!(Camera::default().offset(), (0, 0));
    }

    #[test]
    fn set_moves_the_camera_and_returns_the_previous_offset() {
        let mut cam = Camera::default();
        assert_eq!(cam.set(40.0, 12.0), (0, 0));
        assert_eq!(cam.offset(), (40, 12));
        assert_eq!(cam.set(-3.0, 7.0), (40, 12));
        assert_eq!(cam.offset(), (-3, 7));
    }

    #[test]
    fn the_frame_reset_puts_the_camera_back_at_the_origin() {
        let mut cam = Camera::default();
        cam.set(100.0, 50.0);
        assert_eq!(cam.reset(), (100, 50));
        assert_eq!(cam.offset(), (0, 0));
        assert_eq!(cam.reset(), (0, 0), "resetting at the origin stays put");
    }

    #[test]
    fn fractional_positions_round_to_the_nearest_whole_pixel() {
        let mut cam = Camera::default();
        cam.set(10.4, 10.6);
        assert_eq!(cam.offset(), (10, 11));
        cam.set(-10.4, -10.6);
        assert_eq!(cam.offset(), (-10, -11));
        cam.set(0.5, -0.5);
        assert_eq!(cam.offset(), (1, -1), "halves round away from zero");
    }

    #[test]
    fn non_finite_and_huge_positions_do_not_panic() {
        let mut cam = Camera::default();
        cam.set(f64::NAN, f64::INFINITY);
        assert_eq!(cam.offset(), (0, i32::MAX));
        cam.set(-1e300, 1e300);
        assert_eq!(cam.offset(), (i32::MIN, i32::MAX));
    }
}

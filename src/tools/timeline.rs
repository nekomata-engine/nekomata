//! Timeline geometry for the animation editor's rows: where each
//! **animation frame**'s block sits on the shared ms ruler at the current
//! zoom, and where a row's playhead is. Pure: no drawing, no input. All
//! x positions are relative to the start of the row's time area.

use crate::anim::{Animation, Frame, Mode};

/// The zoom a timeline opens at, in pixels per ms.
const DEFAULT_PX_PER_MS: f32 = 0.5;
pub(super) const MIN_PX_PER_MS: f32 = 0.05;
pub(super) const MAX_PX_PER_MS: f32 = 8.0;
/// How much one mouse-wheel notch zooms.
const ZOOM_PER_NOTCH: f32 = 1.25;
/// The narrowest a block is drawn, however short its frame, so it stays
/// visible and can be picked.
pub(super) const MIN_BLOCK_W: f32 = 24.0;

/// The time axis shared by every row: its zoom and how far it is scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Timeline {
    px_per_ms: f32,
    /// Pixels scrolled off the left of the time area, never negative.
    pub scroll: f32,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            px_per_ms: DEFAULT_PX_PER_MS,
            scroll: 0.0,
        }
    }
}

/// Where a frame's block sits on its row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Block {
    pub x: f32,
    pub w: f32,
}

impl Timeline {
    pub(super) fn ms_to_px(&self, ms: f64) -> f32 {
        (ms * f64::from(self.px_per_ms)) as f32
    }

    pub(super) fn px_to_ms(&self, px: f32) -> f64 {
        f64::from(px) / f64::from(self.px_per_ms)
    }

    /// Zooms by `notches` of the mouse wheel (positive zooms in), keeping
    /// the time under `anchor` (an x in the visible time area) in place.
    pub(super) fn zoom_at(&mut self, notches: f32, anchor: f32) {
        let ms = self.px_to_ms(anchor + self.scroll);
        self.px_per_ms =
            (self.px_per_ms * ZOOM_PER_NOTCH.powf(notches)).clamp(MIN_PX_PER_MS, MAX_PX_PER_MS);
        self.scroll = (self.ms_to_px(ms) - anchor).max(0.0);
    }

    /// Each frame's block, in order: as wide as its duration but never
    /// narrower than [`MIN_BLOCK_W`], each starting where the last ends.
    pub(super) fn blocks(&self, frames: &[Frame]) -> Vec<Block> {
        let mut x = 0.0;
        frames
            .iter()
            .map(|f| {
                let w = self.ms_to_px(f64::from(f.ms)).max(MIN_BLOCK_W);
                let block = Block { x, w };
                x += w;
                block
            })
            .collect()
    }

    /// The playhead's x at `t` seconds: inside the block of the frame the
    /// animation core shows at `t`, as far through it as `t` is through
    /// that frame. `None` for an animation with no frames.
    pub(super) fn playhead(&self, animation: &Animation, t: f64) -> Option<f32> {
        let showing = animation.frame_at(t)?;
        let index = animation
            .frames
            .iter()
            .position(|f| std::ptr::eq(f, showing))?;
        let total_ms: f64 = animation.frames.iter().map(|f| f64::from(f.ms)).sum();
        let ms = t * 1000.0;
        let ms = match animation.mode {
            Mode::Loop => ms.rem_euclid(total_ms),
            Mode::Once => ms.clamp(0.0, total_ms),
        };
        let start_ms: f64 = animation.frames[..index]
            .iter()
            .map(|f| f64::from(f.ms))
            .sum();
        let through = ((ms - start_ms) / f64::from(showing.ms)).clamp(0.0, 1.0) as f32;
        let block = self.blocks(&animation.frames)[index];
        Some(block.x + through * block.w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::Mode;

    fn frames(ms: &[u32]) -> Vec<Frame> {
        ms.iter()
            .enumerate()
            .map(|(i, &ms)| Frame {
                spr: i as i64 + 1,
                ms,
                event: None,
            })
            .collect()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn half_a_pixel_per_ms_at_the_default_zoom() {
        let tl = Timeline::default();
        assert_eq!(tl.ms_to_px(200.0), 100.0);
        assert_eq!(tl.px_to_ms(100.0), 200.0);
    }

    #[test]
    fn each_wheel_notch_zooms_by_a_quarter() {
        let mut tl = Timeline::default();
        tl.zoom_at(1.0, 0.0);
        assert!(close(tl.ms_to_px(200.0), 125.0));
        tl.zoom_at(-2.0, 0.0);
        assert!(close(tl.ms_to_px(200.0), 80.0));
    }

    #[test]
    fn ms_and_px_convert_both_ways_at_several_zooms() {
        for notches in [-8.0, -3.0, 0.0, 2.0, 9.0] {
            let mut tl = Timeline::default();
            tl.zoom_at(notches, 0.0);
            for ms in [0.0, 1.0, 125.0, 2500.0] {
                let back = tl.px_to_ms(tl.ms_to_px(ms));
                assert!((back - ms).abs() < 1e-2, "{ms} ms at {notches} notches");
            }
        }
    }

    #[test]
    fn zoom_stops_at_its_limits() {
        let mut tl = Timeline::default();
        tl.zoom_at(100.0, 0.0);
        assert_eq!(tl.ms_to_px(1.0), MAX_PX_PER_MS);
        tl.zoom_at(-200.0, 0.0);
        assert_eq!(tl.ms_to_px(1.0), MIN_PX_PER_MS);
    }

    #[test]
    fn zooming_keeps_the_time_under_the_cursor_in_place() {
        let mut tl = Timeline {
            scroll: 40.0,
            ..Timeline::default()
        };
        let under = tl.px_to_ms(300.0 + tl.scroll);
        tl.zoom_at(3.0, 300.0);
        assert!((tl.px_to_ms(300.0 + tl.scroll) - under).abs() < 1e-2);
    }

    #[test]
    fn zooming_out_never_scrolls_before_the_start() {
        let mut tl = Timeline::default();
        tl.zoom_at(-3.0, 0.0);
        tl.zoom_at(-3.0, 500.0);
        assert_eq!(tl.scroll, 0.0);
    }

    #[test]
    fn blocks_are_as_wide_as_their_duration_and_follow_each_other() {
        let tl = Timeline::default();
        let blocks = tl.blocks(&frames(&[100, 250]));
        assert_eq!(
            blocks,
            [Block { x: 0.0, w: 50.0 }, Block { x: 50.0, w: 125.0 }]
        );
    }

    #[test]
    fn a_short_frame_keeps_the_minimum_block_width() {
        let tl = Timeline::default();
        let blocks = tl.blocks(&frames(&[100, 4, 100]));
        assert_eq!(
            blocks[1],
            Block {
                x: 50.0,
                w: MIN_BLOCK_W
            }
        );
        assert_eq!(blocks[2].x, 50.0 + MIN_BLOCK_W);
    }

    #[test]
    fn the_playhead_moves_through_the_block_of_the_frame_showing() {
        let tl = Timeline::default();
        let a = Animation {
            mode: Mode::Loop,
            frames: frames(&[100, 4, 100]),
        };
        // Halfway through the first frame.
        assert!(close(tl.playhead(&a, 0.05).unwrap(), 25.0));
        // Halfway through the 4 ms frame, inside its widened block.
        assert!(close(
            tl.playhead(&a, 0.102).unwrap(),
            50.0 + MIN_BLOCK_W / 2.0
        ));
        // A loop wraps: one cycle (204 ms) later is the same place.
        assert!(close(tl.playhead(&a, 0.254).unwrap(), 25.0));
    }

    #[test]
    fn a_once_playhead_rests_at_the_end_when_it_is_over() {
        let tl = Timeline::default();
        let a = Animation {
            mode: Mode::Once,
            frames: frames(&[100, 100]),
        };
        assert!(close(tl.playhead(&a, 5.0).unwrap(), 100.0));
        assert!(close(tl.playhead(&a, -1.0).unwrap(), 0.0));
    }

    #[test]
    fn an_empty_animation_has_no_playhead() {
        let a = Animation {
            mode: Mode::Loop,
            frames: Vec::new(),
        };
        assert_eq!(Timeline::default().playhead(&a, 0.3), None);
    }
}

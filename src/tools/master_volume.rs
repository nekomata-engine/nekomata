//! The master volume encoder in the tools window header. It scales
//! everything the tools window plays (the audio device's master volume)
//! and lives only in memory: it is never written to the project.

use super::encoder::geometry::{self, Curve, Scale, Snap};
use super::encoder::{self, Action, Encoders};
use super::theme;
use sola_raylib::prelude::*;

/// Silent to full, snapping to 5% steps.
const SCALE: Scale = Scale {
    curve: Curve::Linear { min: 0.0, max: 1.0 },
    snap: Snap::Step(0.05),
    per_unit: 1000.0,
};

/// Where the encoder sits in the header, right of the tabs.
const CENTER: Vector2 = Vector2 { x: 1240.0, y: 38.0 };
const RADIUS: f32 = 16.0;

/// The header encoder and its level, full at startup.
pub(super) struct MasterVolume {
    level: f32,
    encoders: Encoders<()>,
}

impl MasterVolume {
    pub(super) fn new() -> Self {
        MasterVolume {
            level: 1.0,
            encoders: Encoders::new(),
        }
    }

    /// Reads the mouse on the encoder and sets the device's master volume
    /// when the level changes.
    pub(super) fn update(&mut self, rl: &RaylibHandle, audio: Option<&RaylibAudio>) {
        let before = self.level;
        for ((), action) in self.encoders.update(rl, &[((), CENTER)], RADIUS) {
            self.level = level_after(self.level, action);
        }
        if self.level != before
            && let Some(audio) = audio
        {
            audio.set_master_volume(self.level);
        }
    }

    /// What the encoder asks of the tools window: see [`encoder::Grip`].
    pub(super) fn grip(&self) -> encoder::Grip {
        self.encoders.grip()
    }

    /// The encoder and a `vol` label, with the level while it turns.
    pub(super) fn draw(&self, d: &mut RaylibDrawHandle, font: &Font) {
        let label = if self.encoders.dragging().is_some() {
            format!("{:.0}%", self.level * 100.0)
        } else {
            "vol".to_string()
        };
        let at = Vector2::new(label_x(font, &label), CENTER.y - SMALL / 2.0);
        d.draw_text_ex(font, &label, at, SMALL, 0.0, theme::TEXT_DIM);
        encoder::draw(d, CENTER, RADIUS, self.level, theme::ACCENT, true, false);
    }
}

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// Where a label left of the encoder starts.
fn label_x(font: &Font, label: &str) -> f32 {
    CENTER.x - RADIUS - 8.0 - font.measure_text(label, SMALL, 0.0).x
}

/// The leftmost x the header's volume label ever reaches (at its widest,
/// "100%" while turning), so the tab bar can stay clear of it.
#[cfg(test)]
pub(super) fn left_edge(font: &Font) -> f32 {
    label_x(font, "100%").min(label_x(font, "vol"))
}

/// The level after the encoder `action`: turns move it, right-click
/// resets it to full.
pub(super) fn level_after(level: f32, action: Action) -> f32 {
    match action {
        Action::Turn {
            travel, fine, snap, ..
        } => SCALE.value_at(geometry::turned(SCALE.to_n(level), travel, fine), snap),
        Action::Reset => 1.0,
        Action::Begin | Action::End | Action::Type => level,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(travel: f32, fine: bool, snap: bool) -> Action {
        Action::Turn {
            travel,
            fine,
            snap,
            tick: false,
        }
    }

    #[test]
    fn turning_moves_the_level_and_keeps_it_between_silent_and_full() {
        assert_eq!(level_after(1.0, turn(-0.25, false, false)), 0.75);
        assert_eq!(level_after(0.5, turn(-0.25, true, false)), 0.475);
        assert_eq!(level_after(0.9, turn(0.5, false, false)), 1.0);
        assert_eq!(level_after(0.1, turn(-0.5, false, false)), 0.0);
        assert_eq!(level_after(0.5, turn(0.012, false, true)), 0.5);
    }

    #[test]
    fn right_click_resets_to_full_and_other_gestures_leave_it() {
        assert_eq!(level_after(0.3, Action::Reset), 1.0);
        for action in [Action::Begin, Action::End, Action::Type] {
            assert_eq!(level_after(0.3, action), 0.3);
        }
    }
}

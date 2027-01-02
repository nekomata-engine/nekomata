//! Where a menu view's rows are. Drawing and tapping share it, so a tap
//! always picks the row under the finger.

use super::View;
use super::settings_menu::SETTINGS_COUNT;
use super::{confirm_clear::CONFIRM_COUNT, input_menu::INPUT_MENU_COUNT, top::top_count};

/// Text height of the menu's font, in pixels of the menu's
/// [screen](crate::ui_scale::UiScreen), as every length here.
const SIZE: f32 = crate::font::MONOGRAM_SIZE as f32;
/// Top of the view's title.
pub(super) const TITLE_Y: f32 = 16.0;
/// Top of what a view draws under its title.
pub(super) const BODY_Y: f32 = TITLE_Y + SIZE + 8.0;

/// A view's rows, one under the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rows {
    top: f32,
    line_h: f32,
    count: usize,
}

impl Rows {
    /// The rows of `view`, or `None` for a view without rows to pick.
    pub fn of(view: View, menu_item_count: usize) -> Option<Self> {
        let (top, gap, count) = match view {
            View::Top => (BODY_Y, 4.0, top_count(menu_item_count)),
            View::SettingsMenu => (BODY_Y, 4.0, SETTINGS_COUNT),
            View::InputMenu => (BODY_Y, 6.0, INPUT_MENU_COUNT),
            // The question takes the first line and a half.
            View::ConfirmClearSave => (BODY_Y + (SIZE + 6.0) * 1.5, 6.0, CONFIRM_COUNT),
            View::InputTester | View::KeyConfig | View::PadConfig => return None,
        };
        Some(Self {
            top,
            line_h: SIZE + gap,
            count,
        })
    }

    /// Top of row `i`'s text.
    pub fn y(&self, i: usize) -> f32 {
        self.top + i as f32 * self.line_h
    }

    /// Bottom of the last row's text.
    #[cfg(test)]
    pub fn bottom(&self) -> f32 {
        self.y(self.count - 1) + SIZE
    }

    /// The row at height `y`. The gap between two rows is split between
    /// them, so a finger never lands on nothing in the middle of the list.
    pub fn at(&self, y: f32) -> Option<usize> {
        let first = self.top - (self.line_h - SIZE) * 0.5;
        let i = ((y - first) / self.line_h).floor();
        (i >= 0.0 && i < self.count as f32).then_some(i as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_anywhere_on_a_rows_text_picks_that_row() {
        for view in [
            View::Top,
            View::SettingsMenu,
            View::InputMenu,
            View::ConfirmClearSave,
        ] {
            let rows = Rows::of(view, 2).unwrap();
            for i in 0..rows.count {
                assert_eq!(rows.at(rows.y(i)), Some(i), "{view:?}");
                assert_eq!(rows.at(rows.y(i) + SIZE - 1.0), Some(i), "{view:?}");
            }
        }
    }

    #[test]
    fn a_tap_above_or_below_the_rows_picks_none() {
        let rows = Rows::of(View::Top, 0).unwrap();
        assert_eq!(rows.at(TITLE_Y), None);
        assert_eq!(rows.at(-50.0), None);
        assert_eq!(rows.at(rows.y(rows.count) + 1.0), None);
    }

    #[test]
    fn the_capture_and_test_views_have_no_rows() {
        for view in [View::InputTester, View::KeyConfig, View::PadConfig] {
            assert_eq!(Rows::of(view, 0), None);
        }
    }
}

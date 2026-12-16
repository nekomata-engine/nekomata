//! Track headers and the patch menu: where their clickable parts sit, as
//! pure functions of the track index, so clicks are tested without a
//! window.
//!
//! A header is two rows: the track's number and name, then M (mute) and S
//! (solo); below, the linked patch (a picker), `^` (open it in the Instrument
//! editor) and `x` (remove the track). Right of the last track, a `+` slot
//! adds one.

use super::{GRID, TRACK_HEADER_H, TRACK_HEADER_Y};
use sola_raylib::prelude::{Rectangle, Vector2};

/// A clickable part of a track header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Name,
    Mute,
    Solo,
    Instrument,
    Open,
    Remove,
}

impl Part {
    pub(super) const ALL: [Part; 6] = [
        Part::Name,
        Part::Mute,
        Part::Solo,
        Part::Instrument,
        Part::Open,
        Part::Remove,
    ];
}

const ROW_H: f32 = 22.0;
const WIDE: f32 = 76.0;
const NARROW: f32 = 14.0;

fn column_x(track: usize) -> f32 {
    GRID.origin.x + GRID.gutter + track as f32 * GRID.col_w
}

/// Where `part` of track `track`'s header sits.
pub(super) fn rect(track: usize, part: Part) -> Rectangle {
    let x = column_x(track);
    let top = TRACK_HEADER_Y + 2.0;
    let bottom = TRACK_HEADER_Y + TRACK_HEADER_H - ROW_H - 2.0;
    let (dx, y, w) = match part {
        Part::Name => (0.0, top, WIDE),
        Part::Mute => (WIDE + 2.0, top, NARROW),
        Part::Solo => (WIDE + NARROW + 4.0, top, NARROW),
        Part::Instrument => (0.0, bottom, WIDE),
        Part::Open => (WIDE + 2.0, bottom, NARROW),
        Part::Remove => (WIDE + NARROW + 4.0, bottom, NARROW),
    };
    Rectangle::new(x + dx, y, w, ROW_H)
}

/// The `+` slot right of the last of `tracks` tracks.
pub(super) fn add_rect(tracks: usize) -> Rectangle {
    Rectangle::new(
        column_x(tracks),
        TRACK_HEADER_Y,
        NARROW + 16.0,
        TRACK_HEADER_H,
    )
}

/// The header part under `mouse`, with its track, among `tracks` tracks.
pub(super) fn part_at(mouse: Vector2, tracks: usize) -> Option<(usize, Part)> {
    (0..tracks).find_map(|t| {
        Part::ALL
            .into_iter()
            .find(|&p| rect(t, p).check_collision_point_rec(mouse))
            .map(|p| (t, p))
    })
}

/// Item `i` of the patch menu opened under `anchor`.
pub(super) fn menu_item_rect(anchor: Rectangle, i: usize) -> Rectangle {
    Rectangle::new(
        anchor.x,
        anchor.y + anchor.height + i as f32 * ROW_H,
        180.0,
        ROW_H,
    )
}

/// The menu item under `mouse`, among `items` items opened under `anchor`.
pub(super) fn menu_item_at(anchor: Rectangle, items: usize, mouse: Vector2) -> Option<usize> {
    (0..items).find(|&i| menu_item_rect(anchor, i).check_collision_point_rec(mouse))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center(r: Rectangle) -> Vector2 {
        Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    #[test]
    fn a_click_on_a_header_part_finds_that_part_of_that_track() {
        for track in 0..3 {
            for part in Part::ALL {
                assert_eq!(part_at(center(rect(track, part)), 3), Some((track, part)));
            }
        }
    }

    #[test]
    fn header_parts_stay_inside_their_column_and_do_not_overlap() {
        for part in Part::ALL {
            let r = rect(1, part);
            assert!(r.x >= column_x(1) && r.x + r.width <= column_x(2) - 4.0);
            for other in Part::ALL.into_iter().filter(|&o| o != part) {
                assert!(
                    !r.check_collision_recs(&rect(1, other)),
                    "{part:?} {other:?}"
                );
            }
        }
    }

    #[test]
    fn a_click_past_the_last_track_or_between_parts_finds_nothing() {
        assert_eq!(part_at(center(rect(2, Part::Name)), 2), None);
        assert_eq!(
            part_at(Vector2::new(column_x(0) + 1.0, TRACK_HEADER_Y - 10.0), 2),
            None
        );
        let add = add_rect(2);
        assert_eq!(part_at(center(add), 2), None);
        assert_eq!(add.x, rect(2, Part::Name).x, "where a third track would go");
    }

    #[test]
    fn menu_items_stack_below_their_anchor() {
        let anchor = rect(0, Part::Instrument);
        assert_eq!(menu_item_at(anchor, 3, center(anchor)), None);
        assert_eq!(
            menu_item_at(anchor, 3, center(menu_item_rect(anchor, 2))),
            Some(2)
        );
        assert_eq!(
            menu_item_at(anchor, 2, center(menu_item_rect(anchor, 2))),
            None
        );
    }
}

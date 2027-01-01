//! The INSTRUMENT strip over the part row: a small encoder for each of the
//! settings that belong to the whole instrument, and the live output.

use super::super::encoder::{self, Small};
use super::super::instrument_banks::INSTRUMENT;
use super::super::instrument_doc::{Document, Field};
use super::super::{scope, theme};
use super::layout::{
    STRIP, STRIP_BOTH_PARTS, STRIP_SENDS, STRIP_TITLE, STRIP_TRACE, strip_knob_center,
};
use sola_raylib::prelude::*;

const TEXT_SIZE: f32 = crate::font::MONOGRAM_SIZE as f32 * 2.0;

/// Draws the strip for `doc`. `selected` is the field of the selected
/// encoder, here or in the part's bank.
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, doc: &Document, selected: Option<Field>) {
    let text = |d: &mut RaylibDrawHandle, s: &str, at: Vector2, color: Color| {
        d.draw_text_ex(font, s, at, TEXT_SIZE, 0.0, color);
    };
    d.draw_rectangle_lines_ex(STRIP, 1.0, theme::BORDER);
    text(d, "INSTRUMENT", STRIP_TITLE, theme::SELECTION);
    if doc.patch().part_count() == 2 {
        text(d, "both parts", STRIP_BOTH_PARTS, theme::TEXT_MUTED);
    }
    text(d, "sends", STRIP_SENDS, theme::TEXT_MUTED);
    for (slot, field) in INSTRUMENT.into_iter().enumerate() {
        let n = doc.patch().knob_n(doc.at(), field);
        let value = field.format(doc.patch().get_at(doc.at(), field));
        let small = Small {
            name: field.label(),
            value: Some((n, &value)),
            color: field.color(),
            selected: selected == Some(field),
        };
        encoder::draw_small(d, font, strip_knob_center(slot), &small);
    }
    d.draw_rectangle_rec(STRIP_TRACE, Color::BLACK);
    draw_trace(d, STRIP_TRACE);
    d.draw_rectangle_lines_ex(STRIP_TRACE, 1.0, theme::BORDER);
}

/// What the audio device is playing now, one sample per pixel.
fn draw_trace(d: &mut RaylibDrawHandle, r: Rectangle) {
    let mut samples = [0.0f32; 1024];
    scope::latest(&mut samples);
    let mid = r.y + r.height / 2.0;
    let amp = r.height / 2.0 - 2.0;
    let n = r.width as usize;
    let points: Vec<Vector2> = (0..n)
        .map(|x| {
            let s = samples[x * samples.len() / n];
            // Whole pixels, hit at their centres: a line exactly on a pixel
            // edge flickers between two rows as near-silence wobbles it.
            let y = (mid - s.clamp(-1.0, 1.0) * amp).round() + 0.5;
            Vector2::new(r.x + x as f32 + 0.5, y)
        })
        .collect();
    d.draw_line_strip(&points, theme::TEXT_MUTED);
}

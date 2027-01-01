//! The INSTRUMENT strip over the part row: its name, and the live output
//! right of its encoders, which [`sections`](super::sections) draws with the
//! part's.

use super::super::instrument_doc::Document;
use super::super::instrument_sections::Section;
use super::super::{scope, theme};
use super::layout::{
    BOTH_PARTS, SENDS, STRIP, STRIP_BOTH_PARTS, STRIP_SENDS, STRIP_TITLE, STRIP_TRACE, TEXT_SIZE,
};
use sola_raylib::prelude::*;

/// Draws the strip for `doc`, but for its encoders.
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, doc: &Document) {
    let text = |d: &mut RaylibDrawHandle, s: &str, at: Vector2, color: Color| {
        d.draw_text_ex(font, s, at, TEXT_SIZE, 0.0, color);
    };
    d.draw_rectangle_lines_ex(STRIP, 1.0, theme::BORDER);
    text(d, Section::Instrument.name(), STRIP_TITLE, theme::SELECTION);
    if doc.patch().part_count() == 2 {
        text(d, BOTH_PARTS, STRIP_BOTH_PARTS, theme::TEXT_MUTED);
    }
    text(d, SENDS, STRIP_SENDS, theme::TEXT_MUTED);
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

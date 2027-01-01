//! What the instrument editor's sections draw beside their encoders: a
//! sample part's waveform, marked where its start, loop start, length and
//! slices fall, the selected modulator's envelope or LFO, each in its
//! field's colour, and the padlocks.

use super::super::instrument_doc::{Field, PartDoc};
use super::super::theme;
use super::super::waveform::{Marks, Waveform};
use super::layout::{LETTER_W, WAVE_W, lines};
use crate::modulator::{EnvSpec, LfoShape, ModKind, ModShape, ModSpec};
use sola_raylib::prelude::*;

/// How many columns a sample's waveform is drawn across: one per pixel
/// inside its frame.
pub(super) const WAVE_COLUMNS: usize = WAVE_W as usize - 2;

/// A drawing's black ground and its frame around `r`; returns the room
/// inside.
fn ground(d: &mut RaylibDrawHandle, r: Rectangle) -> Rectangle {
    d.draw_rectangle_rec(r, Color::BLACK);
    d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    Rectangle::new(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0)
}

/// A sample part's waveform in `r`, one lane per channel, in the amp's
/// colour, with the marks of its controls; or why it can't be drawn.
pub(super) fn draw_wave(
    d: &mut RaylibDrawHandle,
    font: &Font,
    part: &PartDoc,
    wave: Result<&Waveform, String>,
    r: Rectangle,
) {
    let area = ground(d, r);
    let wave = match wave {
        Ok(wave) => wave,
        Err(why) => return draw_reason(d, font, &why, area),
    };
    let lanes = wave.lanes.len().max(1);
    let lane_h = area.height / lanes as f32;
    for (i, lane) in wave.lanes.iter().enumerate() {
        let mid = area.y + lane_h * (i as f32 + 0.5);
        let half = lane_h / 2.0 - 1.0;
        d.draw_line_v(
            Vector2::new(area.x, mid),
            Vector2::new(area.x + area.width, mid),
            theme::SURFACE_HIGH,
        );
        for (x, &(low, high)) in lane.iter().enumerate() {
            let x = area.x + x as f32 + 0.5;
            let top = mid - high.clamp(-1.0, 1.0) * half;
            let bottom = mid - low.clamp(-1.0, 1.0) * half;
            // At least a pixel, so silence still shows as a line.
            d.draw_line_v(
                Vector2::new(x, top),
                Vector2::new(x, bottom.max(top + 1.0)),
                Field::Amp.color(),
            );
        }
    }
    draw_marks(d, &Marks::of(part), area);
}

/// Why there is no waveform, in the usual text when it fits `area`, or else
/// in small text.
fn draw_reason(d: &mut RaylibDrawHandle, font: &Font, why: &str, area: Rectangle) {
    const PAD: f32 = 6.0;
    let size = crate::font::MONOGRAM_SIZE as f32;
    let wrapped = |letter_w: f32| lines(why, ((area.width - 2.0 * PAD) / letter_w) as usize);
    let (broken, size) = match wrapped(LETTER_W) {
        large if large.len() <= 2 => (large, 2.0 * size),
        _ => (wrapped(LETTER_W / 2.0), size),
    };
    for (i, line) in broken.iter().enumerate() {
        let at = Vector2::new(area.x + PAD, area.y + PAD + i as f32 * size);
        d.draw_text_ex(font, line, at, size, 0.0, theme::DANGER);
    }
}

/// The sample controls' [`Marks`] across `area`, each a line in its
/// field's colour: the slice points dim and full height, then in each
/// slice the loop start, the end of the length and the start, the start
/// drawn last so it shows where marks meet.
fn draw_marks(d: &mut RaylibDrawHandle, marks: &Marks, area: Rectangle) {
    // Close marks are thinner, so the waveform shows between them.
    let thick = if marks.start.len() <= 16 { 2.0 } else { 1.0 };
    let line = |d: &mut RaylibDrawHandle, at: f32, thick: f32, color: Color| {
        // Inside the drawing: a mark at the very end sits on its last pixels.
        let x = (at * area.width).round().min(area.width - thick);
        let mark = Rectangle::new(area.x + x, area.y, thick, area.height);
        d.draw_rectangle_rec(mark, color);
    };
    let slice = Field::Slices.color().alpha(0.5);
    for &at in &marks.slices {
        line(d, at, 1.0, slice);
    }
    let stretch = [
        (&marks.loop_start, Field::LoopStart),
        (&marks.end, Field::Length),
        (&marks.start, Field::Start),
    ];
    for (ats, field) in stretch {
        for &at in ats {
            line(d, at, thick, field.color());
        }
    }
}

/// Modulator `m` in `r`: an envelope's outline, or two cycles of an LFO.
pub(super) fn draw_modulator(d: &mut RaylibDrawHandle, m: &ModSpec, r: Rectangle) {
    let inner = ground(d, r);
    // Off the frame, so a line along an edge shows.
    let area = Rectangle::new(
        inner.x + 3.0,
        inner.y + 3.0,
        inner.width - 6.0,
        inner.height - 6.0,
    );
    match m.kind {
        ModKind::Envelope { shape, env } => draw_envelope(d, shape, env, area),
        ModKind::Lfo { shape, .. } => draw_lfo(d, shape, area),
    }
}

fn draw_lfo(d: &mut RaylibDrawHandle, shape: LfoShape, r: Rectangle) {
    let mid = r.y + r.height / 2.0;
    let amp = r.height / 2.0;
    let points: Vec<Vector2> = (0..=160)
        .map(|i| {
            let u = i as f32 / 160.0;
            let phase = (u * 2.0).min(1.999).fract();
            Vector2::new(r.x + u * r.width, mid - shape.at(phase) * amp)
        })
        .collect();
    d.draw_line_strip(&points, Field::ModRate.color());
}

/// An envelope's outline over time, each stage in its field's colour. ADSR
/// shows the sustain for a fixed stretch, and DRUM's decay curves like the
/// engine's. An endless hold (a slide's) shows as a long one.
fn draw_envelope(d: &mut RaylibDrawHandle, shape: ModShape, env: EnvSpec, r: Rectangle) {
    const SUSTAIN_MS: f32 = 250.0;
    const LONGEST_MS: f32 = 2000.0;
    const STEPS: usize = 24;
    let adsr = shape == ModShape::Adsr;
    let floor = if adsr { env.sustain } else { 0.0 };
    let ms = |v: f32| v.min(LONGEST_MS);
    // (field it's coloured by, duration, start level, end level)
    let mut stages = vec![
        (Field::ModAttack, ms(env.attack_ms), 0.0, 1.0),
        (Field::ModHold, ms(env.hold_ms), 1.0, 1.0),
        (Field::ModDecay, ms(env.decay_ms), 1.0, floor),
    ];
    if adsr {
        stages.push((Field::ModSustain, SUSTAIN_MS, floor, floor));
        stages.push((Field::ModRelease, ms(env.release_ms), floor, 0.0));
    }
    let total: f32 = stages.iter().map(|s| s.1).sum::<f32>().max(1.0);
    let height = r.height;
    let base = r.y + r.height;
    d.draw_line_ex(
        Vector2::new(r.x, base),
        Vector2::new(r.x + r.width, base),
        1.0,
        theme::SURFACE_HIGH,
    );
    let mut t = 0.0;
    for (field, ms, from, to) in stages {
        let x0 = r.x + t / total * r.width;
        t += ms;
        let x1 = r.x + t / total * r.width;
        let points: Vec<Vector2> = (0..=STEPS)
            .map(|i| {
                let u = i as f32 / STEPS as f32;
                let left = if field == Field::ModDecay && shape == ModShape::Drum {
                    (1.0 - u) * (1.0 - u)
                } else {
                    1.0 - u
                };
                let level = to + (from - to) * left;
                Vector2::new(x0 + (x1 - x0) * u, base - level * height)
            })
            .collect();
        d.draw_line_strip(&points, field.color());
    }
}

/// A padlock in the middle of `r`: closed, filled and bright when `locked`,
/// open and dim otherwise.
pub(super) fn draw_padlock(d: &mut RaylibDrawHandle, r: Rectangle, locked: bool) {
    let color = if locked {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    };
    let body = Rectangle::new(r.x + 2.0, r.y + 10.0, 12.0, 8.0);
    // The shackle: two posts and a bar; open, one post lifts clear.
    let (left, right) = (body.x + 2.0, body.x + 8.0);
    let top = if locked { r.y + 4.0 } else { r.y + 1.0 };
    let gap = if locked { 0.0 } else { 4.0 };
    for bar in [
        Rectangle::new(left, top, 2.0, body.y - top),
        Rectangle::new(right, top, 2.0, body.y - top - gap),
        Rectangle::new(left, top, right + 2.0 - left, 2.0),
    ] {
        d.draw_rectangle_rec(bar, color);
    }
    if locked {
        d.draw_rectangle_rec(body, color);
    } else {
        d.draw_rectangle_lines_ex(body, 2.0, color);
    }
}

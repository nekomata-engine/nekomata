//! The instrument screen: the display at the top of the editing area,
//! showing the selected part. Its source (a waveform's cycle, or a
//! model's name and controls), its envelope or selected modulator, its
//! pitch curve and placement, and the live output trace, each in its
//! field's colour, with each rolled field's padlock on its own drawing.
//! Also the waveform icons of the part row, which draw a cycle the way
//! the wave drawing does.

use super::super::patch_banks::Element;
use super::super::patch_doc::{Document, Field, Lock, PartDoc};
use super::super::scope;
use super::super::theme;
use super::layout::SCREEN;
use crate::modulator::{LFO_SYNC_CONSTS, LfoRate, ModDest, ModKind, ModShape};
use crate::plaits::{FilterType, Model, dx7};
use crate::synth::Waveform;
use sola_raylib::prelude::*;

const WAVE_BOX: Rectangle = Rectangle {
    x: SCREEN.x + 16.0,
    y: SCREEN.y + 36.0,
    width: 240.0,
    height: 64.0,
};
const PITCH_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x,
    y: WAVE_BOX.y + WAVE_BOX.height + 10.0,
    width: WAVE_BOX.width,
    height: 44.0,
};
const ENV_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x + WAVE_BOX.width + 24.0,
    y: WAVE_BOX.y,
    width: SCREEN.x + SCREEN.width - 16.0 - (WAVE_BOX.x + WAVE_BOX.width + 24.0),
    height: PITCH_BOX.y + PITCH_BOX.height - WAVE_BOX.y,
};
const TRACE_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x,
    y: PITCH_BOX.y + PITCH_BOX.height + 10.0,
    width: SCREEN.width - 32.0,
    height: SCREEN.y + SCREEN.height - 8.0 - (PITCH_BOX.y + PITCH_BOX.height + 10.0),
};

/// The size of the screen's small text.
const SMALL: f32 = crate::font::MONOGRAM_SIZE as f32 * 2.0;

/// A padlock's size, and the distance between two in a row.
const LOCK_SIZE: f32 = 22.0;
const LOCK_STEP: f32 = LOCK_SIZE + 4.0;

/// The locks on each drawing, left to right: the wave and `param` on the
/// wave; the shape, the envelope times and `volume` (its height) on the
/// envelope; `freq` and the slide on the pitch curve.
const LOCK_ROWS: [(Rectangle, &[Lock]); 3] = [
    (WAVE_BOX, &[Lock::Wave, Lock::Field(Field::Param)]),
    (
        ENV_BOX,
        &[
            Lock::Shape,
            Lock::Field(Field::Attack),
            Lock::Field(Field::Hold),
            Lock::Field(Field::Decay),
            Lock::Field(Field::Sustain),
            Lock::Field(Field::Release),
            Lock::Field(Field::Volume),
        ],
    ),
    (
        PITCH_BOX,
        &[
            Lock::Field(Field::Freq),
            Lock::Field(Field::Slide),
            Lock::Field(Field::SlideMs),
        ],
    ),
];

/// Every padlock and where it sits: a row in the top right corner of its
/// drawing.
pub(super) fn lock_spots() -> Vec<(Lock, Rectangle)> {
    LOCK_ROWS
        .iter()
        .flat_map(|(r, locks)| {
            let x0 = r.x + r.width - locks.len() as f32 * LOCK_STEP;
            locks.iter().enumerate().map(move |(i, lock)| {
                let x = x0 + i as f32 * LOCK_STEP;
                (*lock, Rectangle::new(x, r.y + 2.0, LOCK_SIZE, LOCK_SIZE))
            })
        })
        .collect()
}

/// The padlock under `point`, if any.
pub(super) fn lock_at(point: Vector2) -> Option<Lock> {
    lock_spots()
        .into_iter()
        .find(|(_, r)| r.check_collision_point_rec(point))
        .map(|(lock, _)| lock)
}

/// A padlock's colour: its field's, or the text colour for the wave and
/// the shape, which aren't fields.
fn lock_color(lock: Lock) -> Color {
    match lock {
        Lock::Field(field) => field.color(),
        Lock::Wave | Lock::Shape => theme::TEXT,
    }
}

/// The display-only screen for the selected part: its source, its
/// envelope or selected modulator, its pitch curve and the live output
/// trace, each in its field's colour, and the padlocks. `outlined` is the
/// drawing the showing bank drives; `shown` is the field being turned,
/// whose name and value appear while it turns.
pub(super) fn draw(
    d: &mut RaylibDrawHandle,
    font: &Font,
    doc: &Document,
    outlined: Element,
    shown: Option<Field>,
) {
    let patch = doc.patch();
    let at = doc.at();
    let part = patch.part(at.part);
    d.draw_rectangle_rounded(SCREEN, 0.06, 8, Color::BLACK);
    d.draw_rectangle_rounded_lines_ex(SCREEN, 0.06, 8, 2.0, theme::BORDER);

    match part.model {
        None => draw_wave(d, part, WAVE_BOX),
        Some(model) => draw_model(d, font, part, model, WAVE_BOX),
    }
    match part.mods {
        None => draw_envelope(d, patch.volume, part, ENV_BOX),
        Some(_) => draw_modulator(d, font, part, at.slot, ENV_BOX),
    }
    draw_pitch(d, font, part, PITCH_BOX);
    draw_trace(d, TRACE_BOX);

    let r = match outlined {
        Element::Wave => WAVE_BOX,
        Element::Envelope => ENV_BOX,
        Element::PitchCurve => PITCH_BOX,
    };
    let r = Rectangle::new(r.x - 6.0, r.y - 6.0, r.width + 12.0, r.height + 12.0);
    d.draw_rectangle_rounded_lines_ex(r, 0.08, 6, 2.0, theme::TEXT);

    for (lock, r) in lock_spots() {
        // A black backing keeps the padlock readable over the drawing.
        d.draw_rectangle_rec(r, Color::BLACK);
        draw_padlock(d, r, lock_color(lock), doc.is_locked(lock));
    }

    let title = Vector2::new(SCREEN.x + 20.0, SCREEN.y + 8.0);
    match shown {
        Some(field) => {
            let s = format!("{} {}", field.key(), field.format(patch.get_at(at, field)));
            d.draw_text_ex(font, &s, title, SMALL, 0.0, field.color());
        }
        None => {
            let s = format!("part {} of {}", at.part + 1, patch.part_count());
            d.draw_text_ex(font, &s, title, SMALL, 0.0, theme::TEXT_MUTED);
        }
    }
}

/// A model part's source: the model's name, a bar for each control in its
/// field's colour, and what else shapes its sound (the DX7 voice, the
/// filter, the gate).
fn draw_model(d: &mut RaylibDrawHandle, font: &Font, part: &PartDoc, model: Model, r: Rectangle) {
    let text = |d: &mut RaylibDrawHandle, s: &str, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(r.x, y), SMALL, 0.0, color);
    };
    text(d, model.lua_name(), r.y, theme::TEXT);
    let bars = [
        (Field::Harmonics, part.harmonics),
        (Field::Timbre, part.timbre),
        (Field::Morph, part.morph),
    ];
    let bar_w = (r.width - 2.0 * 8.0) / 3.0;
    for (i, (field, v)) in bars.into_iter().enumerate() {
        let x = r.x + i as f32 * (bar_w + 8.0);
        let back = Rectangle::new(x, r.y + 24.0, bar_w, 10.0);
        d.draw_rectangle_rec(back, theme::SURFACE_HIGH);
        d.draw_rectangle_rec(
            Rectangle::new(x, back.y, bar_w * v.clamp(0.0, 1.0), back.height),
            field.color(),
        );
    }
    let mut notes = Vec::new();
    if model == Model::SixOp {
        notes.push(dx7::voice(part.dx7).name());
    }
    if let Some(filter) = part.filter {
        notes.push(filter_name(filter).to_string());
    }
    if part.low_pass_gate {
        notes.push("gate".into());
    }
    text(d, &notes.join("  "), r.y + 40.0, theme::TEXT_DIM);
}

/// A filter type's name as its combo box shows it.
pub(super) fn filter_name(filter: FilterType) -> &'static str {
    match filter {
        FilterType::LowPass => "LOWPASS",
        FilterType::HighPass => "HIGHPASS",
        FilterType::BandPass => "BANDPASS",
        FilterType::Notch => "NOTCH",
    }
}

/// The selected modulator: an envelope's outline or two cycles of an
/// LFO, in the amount's colour, under a line naming its slot, destination
/// and amount.
fn draw_modulator(
    d: &mut RaylibDrawHandle,
    font: &Font,
    part: &PartDoc,
    slot: usize,
    r: Rectangle,
) {
    let Some(m) = part.modulator(slot) else {
        let s = "no modulators: add an envelope or an LFO";
        d.draw_text_ex(
            font,
            s,
            Vector2::new(r.x, r.y),
            SMALL,
            0.0,
            theme::TEXT_MUTED,
        );
        return;
    };
    let caption = format!(
        "mod {} > {} {}",
        slot + 1,
        dest_name(m.dest),
        Field::ModAmount.format(m.amount)
    );
    d.draw_text_ex(
        font,
        &caption,
        Vector2::new(r.x, r.y),
        SMALL,
        0.0,
        Field::ModAmount.color(),
    );
    let body = Rectangle::new(r.x, r.y + 24.0, r.width, r.height - 24.0);
    match m.kind {
        ModKind::Envelope { shape, env } => {
            let p = PartDoc {
                shape,
                attack: env.attack_ms,
                hold: env.hold_ms,
                decay: env.decay_ms,
                sustain: env.sustain,
                release: env.release_ms,
                ..part.clone()
            };
            draw_envelope(d, 1.0, &p, body);
        }
        ModKind::Lfo { shape, rate } => {
            let mid = body.y + body.height / 2.0;
            let amp = body.height / 2.0 - 2.0;
            let points: Vec<Vector2> = (0..=160)
                .map(|i| {
                    let u = i as f32 / 160.0;
                    let phase = (u * 2.0).min(1.999).fract();
                    Vector2::new(body.x + u * body.width, mid - shape.at(phase) * amp)
                })
                .collect();
            d.draw_line_strip(&points, Field::ModRate.color());
            let rate = rate_text(rate);
            d.draw_text_ex(
                font,
                &rate,
                Vector2::new(r.x + r.width - 120.0, r.y),
                SMALL,
                0.0,
                Field::ModRate.color(),
            );
        }
    }
}

/// A destination's name, as its combo box shows it.
pub(super) fn dest_name(dest: ModDest) -> &'static str {
    ModDest::LUA_CONSTS
        .iter()
        .find(|(_, _, d)| *d == dest)
        .map_or("?", |(name, _, _)| name)
}

/// An LFO's rate: Hz, or its sync division's name.
fn rate_text(rate: LfoRate) -> String {
    match rate {
        LfoRate::Hz(hz) => Field::ModRate.format(hz),
        LfoRate::Beats(beats) => LFO_SYNC_CONSTS
            .iter()
            .find(|(_, _, b)| *b == beats)
            .map_or_else(|| format!("{beats} beats"), |(name, _, _)| name.to_string()),
    }
}

/// One cycle of `wave` drawn across `r`, inset: a waveform button's icon.
pub(super) fn draw_wave_icon(d: &mut RaylibDrawHandle, wave: Waveform, r: Rectangle, color: Color) {
    let param = if wave == Waveform::Square { 0.5 } else { 0.0 };
    let inset = Rectangle::new(r.x + 10.0, r.y + 10.0, r.width - 20.0, r.height - 20.0);
    for pair in wave_points(wave, param, 1.0, 24, inset).windows(2) {
        d.draw_line_ex(pair[0], pair[1], 2.0, color);
    }
}

/// `cycles` cycles of `wave` at `param` filling `r`, as `segments` line
/// segments. Each cycle is sampled just short of its end, so its last
/// point isn't the next cycle's first and a square's edge lands inside.
fn wave_points(
    wave: Waveform,
    param: f32,
    cycles: f32,
    segments: usize,
    r: Rectangle,
) -> Vec<Vector2> {
    let (mid, amp) = (r.y + r.height / 2.0, r.height / 2.0);
    // A fixed seed keeps the noise drawing still.
    let mut rng = 0x2545_f491_u32;
    (0..=segments)
        .map(|i| {
            let u = i as f32 / segments as f32;
            let t = (u * cycles).min(cycles - 0.001).fract();
            let s = crate::synth::sample(wave, t, param, &mut rng);
            Vector2::new(r.x + u * r.width, mid - s.clamp(-1.0, 1.0) * amp)
        })
        .collect()
}

/// Two cycles of the part's wave at its `param`, in `param`'s colour.
fn draw_wave(d: &mut RaylibDrawHandle, part: &PartDoc, r: Rectangle) {
    let inset = Rectangle::new(r.x, r.y + 4.0, r.width, r.height - 8.0);
    let points = wave_points(part.wave, part.param, 2.0, 160, inset);
    d.draw_line_strip(&points, Field::Param.color());
}

/// The part's flat envelope's outline over time, each stage in its
/// field's colour and `volume` of the box tall. ADSR shows the sustain
/// for a fixed stretch, and DRUM's decay curves like the engine's. An
/// endless hold (a slide modulator's) shows as a long one.
fn draw_envelope(d: &mut RaylibDrawHandle, volume: f32, part: &PartDoc, r: Rectangle) {
    const SUSTAIN_MS: f32 = 250.0;
    const LONGEST_MS: f32 = 2000.0;
    const STEPS: usize = 24;
    let adsr = part.shape == ModShape::Adsr;
    let floor = if adsr { part.sustain } else { 0.0 };
    let ms = |v: f32| v.min(LONGEST_MS);
    // (field it's coloured by, duration, start level, end level)
    let mut stages = vec![
        (Field::Attack, ms(part.attack), 0.0, 1.0),
        (Field::Hold, ms(part.hold), 1.0, 1.0),
        (Field::Decay, ms(part.decay), 1.0, floor),
    ];
    if adsr {
        stages.push((Field::Sustain, SUSTAIN_MS, floor, floor));
        stages.push((Field::Release, ms(part.release), floor, 0.0));
    }
    let total: f32 = stages.iter().map(|s| s.1).sum::<f32>().max(1.0);
    let height = (r.height - 4.0) * volume;
    let base = r.y + r.height - 2.0;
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
                let left = if field == Field::Decay && part.shape == ModShape::Drum {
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

/// The part's pitch over time against a line at the note: the slide ramp
/// in `slide_ms`'s colour, then the slid-to pitch in `slide`'s (none with
/// `mods`), shifted by the transpose; and its placement in words.
fn draw_pitch(d: &mut RaylibDrawHandle, font: &Font, part: &PartDoc, r: Rectangle) {
    let note = r.y + r.height / 2.0;
    // Two octaves fill half the box.
    let per_semitone = (r.height / 2.0 - 4.0) / 24.0;
    let mid = note - part.transpose.clamp(-24.0, 24.0) * per_semitone;
    let slide = if part.mods.is_none() { part.slide } else { 0.0 };
    let total = (part.slide_ms * 1.5).max(100.0);
    let end = Vector2::new(
        r.x + (part.slide_ms / total).min(1.0) * r.width,
        mid - slide.clamp(-24.0, 24.0) * per_semitone,
    );
    d.draw_line_ex(
        Vector2::new(r.x, note),
        Vector2::new(r.x + r.width, note),
        1.0,
        theme::SURFACE_HIGH,
    );
    d.draw_line_ex(Vector2::new(r.x, mid), end, 3.0, Field::SlideMs.color());
    d.draw_line_ex(
        end,
        Vector2::new(r.x + r.width, end.y),
        3.0,
        Field::Slide.color(),
    );
    d.draw_text_ex(
        font,
        &placement_text(part),
        Vector2::new(r.x, r.y + r.height + 2.0),
        SMALL * 0.5,
        0.0,
        theme::TEXT_DIM,
    );
}

/// The part's placement in words: what isn't the note as played.
fn placement_text(part: &PartDoc) -> String {
    let mut words = Vec::new();
    if part.transpose != 0.0 {
        words.push(Field::Transpose.format(part.transpose));
    }
    if part.detune != 0.0 {
        words.push(Field::Detune.format(part.detune));
    }
    if let Some(hz) = part.pin {
        words.push(format!("pin {}", Field::Pin.format(hz)));
    }
    if part.delay != 0.0 {
        words.push(format!("delay {}", Field::Delay.format(part.delay)));
    }
    words.join("  ")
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

/// A padlock inside `r`: closed and filled when `locked`, open otherwise.
fn draw_padlock(d: &mut RaylibDrawHandle, r: Rectangle, color: Color, locked: bool) {
    let body = Rectangle::new(
        r.x + 5.0,
        r.y + r.height / 2.0,
        r.width - 10.0,
        r.height / 2.0 - 4.0,
    );
    let cx = r.x + r.width / 2.0;
    let lift = if locked { 0.0 } else { 3.0 };
    let top = r.y + 4.0 - lift;
    let half = body.width / 2.0 - 2.0;
    // The shackle: two posts and a bar; open, one post lifts clear.
    d.draw_line_ex(
        Vector2::new(cx - half, body.y),
        Vector2::new(cx - half, top),
        2.0,
        color,
    );
    d.draw_line_ex(
        Vector2::new(cx + half, body.y - lift),
        Vector2::new(cx + half, top),
        2.0,
        color,
    );
    d.draw_line_ex(
        Vector2::new(cx - half, top),
        Vector2::new(cx + half, top),
        2.0,
        color,
    );
    if locked {
        d.draw_rectangle_rec(body, color);
    } else {
        d.draw_rectangle_lines_ex(body, 2.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulator::ModSpec;

    /// The drawing each lock belongs on, written out independently of
    /// `LOCK_ROWS`.
    fn drawing_of(lock: Lock) -> Rectangle {
        match lock {
            Lock::Wave | Lock::Field(Field::Param) => WAVE_BOX,
            Lock::Field(Field::Freq | Field::Slide | Field::SlideMs) => PITCH_BOX,
            Lock::Shape
            | Lock::Field(
                Field::Attack
                | Field::Hold
                | Field::Decay
                | Field::Sustain
                | Field::Release
                | Field::Volume,
            ) => ENV_BOX,
            Lock::Field(other) => panic!("{other:?} has no padlock"),
        }
    }

    fn inside(inner: Rectangle, outer: Rectangle) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height
    }

    fn every_lock() -> Vec<Lock> {
        let mut locks = vec![Lock::Wave, Lock::Shape];
        locks.extend(Field::ROLLED.map(Lock::Field));
        locks
    }

    #[test]
    fn every_lock_sits_once_on_its_own_drawing() {
        let spots = lock_spots();
        for lock in every_lock() {
            let mine: Vec<Rectangle> = spots
                .iter()
                .filter(|(l, _)| *l == lock)
                .map(|(_, r)| *r)
                .collect();
            assert_eq!(mine.len(), 1, "{lock:?} has {} padlocks", mine.len());
            assert!(
                inside(mine[0], drawing_of(lock)),
                "{lock:?} is off its drawing"
            );
        }
        assert_eq!(spots.len(), every_lock().len());
    }

    #[test]
    fn padlocks_do_not_overlap() {
        let spots = lock_spots();
        for (i, (a, ra)) in spots.iter().enumerate() {
            for (b, rb) in &spots[i + 1..] {
                assert!(!ra.check_collision_recs(rb), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn a_click_on_a_padlock_finds_its_lock() {
        for (lock, r) in lock_spots() {
            let centre = Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
            assert_eq!(lock_at(centre), Some(lock));
        }
        let wave_bottom_left = Vector2::new(WAVE_BOX.x + 4.0, WAVE_BOX.y + WAVE_BOX.height - 4.0);
        assert_eq!(lock_at(wave_bottom_left), None);
    }

    #[test]
    fn the_screen_s_drawings_fit_inside_it() {
        for r in [WAVE_BOX, PITCH_BOX, ENV_BOX, TRACE_BOX] {
            assert!(inside(r, SCREEN), "{r:?}");
            assert!(r.height >= 20.0, "{r:?} is too short to read");
        }
    }

    #[test]
    fn a_placement_lists_only_what_moves_the_part() {
        let doc = crate::tools::patch_doc::load(
            "return { model = synth.VA, transpose = 7, pin = 440, delay = 30 }",
        )
        .unwrap();
        assert_eq!(placement_text(&doc.first), "+7.0st  pin A4 440  delay 30ms");
        let plain = crate::tools::patch_doc::load("return {}").unwrap();
        assert_eq!(placement_text(&plain.first), "");
    }

    #[test]
    fn a_synced_lfo_s_rate_is_named_by_its_division() {
        assert_eq!(rate_text(LfoRate::Beats(0.5)), "SYNC_1_8");
        assert_eq!(rate_text(LfoRate::Hz(4.0)), "4.00Hz");
        let m = ModSpec::lfo(
            crate::modulator::LfoShape::Sine,
            LfoRate::Hz(1.0),
            ModDest::Cutoff,
            0.5,
        );
        assert_eq!(dest_name(m.dest), "CUTOFF");
    }

    #[test]
    fn a_wave_icon_is_one_cycle_across_its_box() {
        let r = Rectangle::new(0.0, 0.0, 100.0, 40.0);
        let points = wave_points(Waveform::Square, 0.5, 1.0, 24, r);
        assert_eq!(points.len(), 25);
        assert_eq!(points[0].x, 0.0);
        assert_eq!(points[24].x, 100.0);
        // A square at half width: high for the first half, low for the second.
        assert!(points[..12].iter().all(|p| p.y == 0.0), "{points:?}");
        assert!(points[13..].iter().all(|p| p.y == 40.0), "{points:?}");
    }
}

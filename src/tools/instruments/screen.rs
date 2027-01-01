//! The instrument screen: the display at the top of the editing area,
//! showing the selected part. Its source (its model's name and controls,
//! or its sample's name and waveform, a lane per channel, marked where
//! its start, loop start, length and slices fall),
//! its envelope or selected modulator, its pitch curve and placement, and
//! the live output trace, each in its field's colour, with each rolled
//! field's padlock on its own drawing.

use super::super::instrument_banks::Element;
use super::super::instrument_doc::{Document, Field, PartDoc, Word};
use super::super::instrument_roll::Lock;
use super::super::scope;
use super::super::theme;
use super::super::waveform::{Marks, Waveform};
use super::layout::SCREEN;
use crate::modulator::{LFO_SYNC_CONSTS, LfoRate, ModDest, ModKind, ModShape};
use crate::plaits::{FilterType, Model, dx7};
use crate::sample::PlayMode;
use sola_raylib::prelude::*;

const SOURCE_BOX: Rectangle = Rectangle {
    x: SCREEN.x + 16.0,
    y: SCREEN.y + 36.0,
    // Room for the longest model name beside the source's four padlocks.
    width: 340.0,
    height: 64.0,
};
const PITCH_BOX: Rectangle = Rectangle {
    x: SOURCE_BOX.x,
    y: SOURCE_BOX.y + SOURCE_BOX.height + 10.0,
    width: SOURCE_BOX.width,
    height: 44.0,
};
const ENV_BOX: Rectangle = Rectangle {
    x: SOURCE_BOX.x + SOURCE_BOX.width + 24.0,
    y: SOURCE_BOX.y,
    width: SCREEN.x + SCREEN.width - 16.0 - (SOURCE_BOX.x + SOURCE_BOX.width + 24.0),
    height: PITCH_BOX.y + PITCH_BOX.height - SOURCE_BOX.y,
};
const TRACE_BOX: Rectangle = Rectangle {
    x: SOURCE_BOX.x,
    y: PITCH_BOX.y + PITCH_BOX.height + 10.0,
    width: SCREEN.width - 32.0,
    height: SCREEN.y + SCREEN.height - 8.0 - (PITCH_BOX.y + PITCH_BOX.height + 10.0),
};

/// The size of the screen's small text.
const SMALL: f32 = crate::font::MONOGRAM_SIZE as f32 * 2.0;

/// How wide a letter of it is.
const LETTER_W: f32 = 12.0;

/// A padlock's size, and the distance between two in a row.
const LOCK_SIZE: f32 = 22.0;
const LOCK_STEP: f32 = LOCK_SIZE + 4.0;

/// The locks on each drawing, left to right: the model and its controls
/// on the source; the level envelope's shape and times on the envelope;
/// the transpose and the pitch envelope on the pitch curve.
const LOCK_ROWS: [(Rectangle, &[Lock]); 3] = [
    (
        SOURCE_BOX,
        &[
            Lock::Model,
            Lock::Field(Field::Harmonics),
            Lock::Field(Field::Timbre),
            Lock::Field(Field::Morph),
        ],
    ),
    (
        ENV_BOX,
        &[
            Lock::Shape,
            Lock::Level(Field::ModAttack),
            Lock::Level(Field::ModHold),
            Lock::Level(Field::ModDecay),
            Lock::Level(Field::ModSustain),
            Lock::Level(Field::ModRelease),
        ],
    ),
    (
        PITCH_BOX,
        &[
            Lock::PitchTime,
            Lock::PitchAmount,
            Lock::Field(Field::Transpose),
        ],
    ),
];

/// Every padlock `part` has ([`Lock::applies_to`]) and where it sits: a
/// row in the top right corner of its drawing.
pub(super) fn lock_spots(part: &PartDoc) -> Vec<(Lock, Rectangle)> {
    LOCK_ROWS
        .iter()
        .flat_map(|(r, locks)| {
            let x0 = r.x + r.width - locks.len() as f32 * LOCK_STEP;
            locks.iter().enumerate().map(move |(i, lock)| {
                let x = x0 + i as f32 * LOCK_STEP;
                (*lock, Rectangle::new(x, r.y + 2.0, LOCK_SIZE, LOCK_SIZE))
            })
        })
        .filter(|(lock, _)| lock.applies_to(part))
        .collect()
}

/// `part`'s padlock under `point`, if any.
pub(super) fn lock_at(point: Vector2, part: &PartDoc) -> Option<Lock> {
    lock_spots(part)
        .into_iter()
        .find(|(_, r)| r.check_collision_point_rec(point))
        .map(|(lock, _)| lock)
}

/// A padlock's colour: its field's on the drawing, or the text colour for
/// the model and the shape, which aren't fields.
fn lock_color(lock: Lock) -> Color {
    match lock {
        Lock::Field(field) | Lock::Level(field) => field.color(),
        Lock::PitchAmount => Field::Slide.color(),
        Lock::PitchTime => Field::SlideMs.color(),
        Lock::Model | Lock::Shape => theme::TEXT,
    }
}

/// The display-only screen for the selected part: its source, its
/// envelope or selected modulator, its pitch curve and the live output
/// trace, each in its field's colour, and the padlocks. `outlined` is the
/// drawing the showing bank drives; `shown` is the field being turned,
/// whose name and value appear while it turns. `wave` is a sample part's
/// [`Waveform`] across [`WAVE_COLUMNS`], or why it has none.
pub(super) fn draw(
    d: &mut RaylibDrawHandle,
    font: &Font,
    doc: &Document,
    outlined: Element,
    shown: Option<Field>,
    wave: Option<Result<&Waveform, String>>,
) {
    let patch = doc.patch();
    let at = doc.at();
    let part = patch.part(at.part);
    d.draw_rectangle_rounded(SCREEN, 0.06, 8, Color::BLACK);
    d.draw_rectangle_rounded_lines_ex(SCREEN, 0.06, 8, 2.0, theme::BORDER);

    match (&part.sample, wave) {
        (Some(stem), Some(wave)) => draw_sample(d, font, part, stem, wave, SOURCE_BOX),
        _ => draw_model(d, font, part, SOURCE_BOX),
    }
    match part.mods {
        None => draw_envelope(d, patch.volume, part, ENV_BOX),
        Some(_) => draw_modulator(d, font, part, at.slot, ENV_BOX),
    }
    draw_pitch(d, font, part, PITCH_BOX);
    draw_trace(d, TRACE_BOX);

    let r = match outlined {
        Element::Source => SOURCE_BOX,
        Element::Envelope => ENV_BOX,
        Element::PitchCurve => PITCH_BOX,
    };
    let r = Rectangle::new(r.x - 6.0, r.y - 6.0, r.width + 12.0, r.height + 12.0);
    d.draw_rectangle_rounded_lines_ex(r, 0.08, 6, 2.0, theme::TEXT);

    for (lock, r) in lock_spots(part) {
        // A black backing keeps the padlock readable over the drawing.
        d.draw_rectangle_rec(r, Color::BLACK);
        draw_padlock(d, r, lock_color(lock), doc.is_locked(lock));
    }

    let title = Vector2::new(SCREEN.x + 20.0, SCREEN.y + 8.0);
    match shown {
        Some(field) => {
            // A chord or a word reads as its name alone.
            let choice = (field == Field::Harmonics)
                .then(|| part.harmonics_choice())
                .flatten();
            let s = choice.unwrap_or_else(|| {
                format!("{} {}", field.key(), field.format(patch.get_at(at, field)))
            });
            d.draw_text_ex(font, &s, title, SMALL, 0.0, field.color());
        }
        None => {
            let s = format!("part {} of {}", at.part + 1, patch.part_count());
            d.draw_text_ex(font, &s, title, SMALL, 0.0, theme::TEXT_MUTED);
        }
    }
}

/// The part's source: the model's name, a bar for each control in its
/// field's colour, and what else shapes its sound (the DX7 voice, the
/// filter, the gate, the words it speaks).
fn draw_model(d: &mut RaylibDrawHandle, font: &Font, part: &PartDoc, r: Rectangle) {
    let model = part.model;
    let text = |d: &mut RaylibDrawHandle, s: &str, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(r.x, y), SMALL, 0.0, color);
    };
    let mut title = model.lua_name().to_string();
    if model == Model::SixOp {
        // Left of the padlocks.
        title.push_str("  drop a .syx");
    }
    text(d, &title, r.y, theme::TEXT);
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
    if model == Model::Speech {
        let words: Vec<String> = part.words.iter().flatten().map(Word::label).collect();
        if !words.is_empty() {
            notes.push(words.join(", "));
        }
    }
    // A long list of words is cut at the drawing's edge: the words picker
    // lists them all.
    let room = (r.width / LETTER_W) as usize;
    let notes: String = notes.join("  ").chars().take(room).collect();
    text(d, &notes, r.y + 40.0, theme::TEXT_DIM);
}

/// How many columns a sample's waveform is drawn across: one per pixel of
/// the source drawing.
pub(super) const WAVE_COLUMNS: usize = SOURCE_BOX.width as usize;

/// A sample part's source: the sample's stem and what else shapes its
/// sound (the filter), over its waveform, one lane per channel, in the
/// amp's colour. A file that can't be drawn says why instead.
fn draw_sample(
    d: &mut RaylibDrawHandle,
    font: &Font,
    part: &PartDoc,
    stem: &str,
    wave: Result<&Waveform, String>,
    r: Rectangle,
) {
    let mut title = format!("SAMPLE {stem}  {}", play_mode_name(part.play_mode));
    if let Some(filter) = part.filter {
        title.push_str("  ");
        title.push_str(filter_name(filter));
    }
    d.draw_text_ex(
        font,
        &title,
        Vector2::new(r.x, r.y),
        SMALL,
        0.0,
        theme::TEXT,
    );
    let area = Rectangle::new(r.x, r.y + 22.0, r.width, r.height - 22.0);
    let wave = match wave {
        Ok(wave) => wave,
        Err(why) => {
            let at = Vector2::new(area.x, area.y + 4.0);
            d.draw_text_ex(font, &why, at, SMALL, 0.0, theme::DANGER);
            return;
        }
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

/// The sample controls' [`Marks`] across `area`, each a line in its
/// field's colour: the slice points dim and full height, then in each
/// slice the loop start, the end of the length and the start, the start
/// drawn last so it shows where marks meet.
fn draw_marks(d: &mut RaylibDrawHandle, marks: &Marks, area: Rectangle) {
    let line = |d: &mut RaylibDrawHandle, at: f32, inset: f32, color: Color| {
        // Inside the drawing: a mark at the very end sits on its last pixel.
        let x = (area.x + at * area.width).min(area.x + area.width - 1.0) + 0.5;
        d.draw_line_v(
            Vector2::new(x, area.y + inset),
            Vector2::new(x, area.y + area.height - inset),
            color,
        );
    };
    let slice = Field::Slices.color().alpha(0.5);
    for &at in &marks.slices {
        line(d, at, 0.0, slice);
    }
    let stretch = [
        (&marks.loop_start, Field::LoopStart),
        (&marks.end, Field::Length),
        (&marks.start, Field::Start),
    ];
    for (ats, field) in stretch {
        for &at in ats {
            line(d, at, 2.0, field.color());
        }
    }
}

/// A play mode's name as its combo box shows it: its constant's name.
pub(super) fn play_mode_name(mode: PlayMode) -> &'static str {
    PlayMode::LUA_CONSTS
        .iter()
        .find(|(_, _, m)| *m == mode)
        .map_or("FORWARD", |(name, _, _)| name)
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
            Lock::Model | Lock::Field(Field::Harmonics | Field::Timbre | Field::Morph) => {
                SOURCE_BOX
            }
            Lock::Field(Field::Transpose) | Lock::PitchAmount | Lock::PitchTime => PITCH_BOX,
            Lock::Shape | Lock::Level(_) => ENV_BOX,
            Lock::Field(other) => panic!("{other:?} has no padlock"),
        }
    }

    fn part(text: &str) -> PartDoc {
        crate::tools::instrument_doc::load(text).unwrap().first
    }

    /// A part that has every padlock.
    fn model_part() -> PartDoc {
        part("return { model = synth.VA, slide = 5 }")
    }

    fn inside(inner: Rectangle, outer: Rectangle) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height
    }

    fn every_lock() -> Vec<Lock> {
        let mut locks = vec![Lock::Model, Lock::Shape, Lock::PitchAmount, Lock::PitchTime];
        locks.extend(Lock::FIELDS.map(Lock::Field));
        locks.extend(Lock::LEVEL.map(Lock::Level));
        locks
    }

    #[test]
    fn every_lock_sits_once_on_its_own_drawing() {
        let spots = lock_spots(&model_part());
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
        let spots = lock_spots(&model_part());
        for (i, (a, ra)) in spots.iter().enumerate() {
            for (b, rb) in &spots[i + 1..] {
                assert!(!ra.check_collision_recs(rb), "{a:?} overlaps {b:?}");
            }
        }
    }

    fn centre(r: Rectangle) -> Vector2 {
        Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    #[test]
    fn a_click_on_a_padlock_finds_its_lock() {
        let part = model_part();
        for (lock, r) in lock_spots(&part) {
            assert_eq!(lock_at(centre(r), &part), Some(lock));
        }
        let source_bottom_left =
            Vector2::new(SOURCE_BOX.x + 4.0, SOURCE_BOX.y + SOURCE_BOX.height - 4.0);
        assert_eq!(lock_at(source_bottom_left, &part), None);
    }

    #[test]
    fn a_sample_part_has_no_padlock_on_its_source() {
        let sample = part("return { sample = \"kick\", slide = 5 }");
        for (lock, r) in lock_spots(&model_part()) {
            let on_source = inside(r, SOURCE_BOX);
            let found = lock_at(centre(r), &sample);
            assert_eq!(found.is_none(), on_source, "{lock:?}");
        }
    }

    #[test]
    fn a_part_without_a_pitch_envelope_has_no_padlock_for_its_time() {
        let still = part("return { model = synth.VA }");
        let locks: Vec<Lock> = lock_spots(&still).into_iter().map(|(l, _)| l).collect();
        assert!(!locks.contains(&Lock::PitchTime));
        assert!(locks.contains(&Lock::PitchAmount));
    }

    #[test]
    fn the_screen_s_drawings_fit_inside_it() {
        for r in [SOURCE_BOX, PITCH_BOX, ENV_BOX, TRACE_BOX] {
            assert!(inside(r, SCREEN), "{r:?}");
            assert!(r.height >= 20.0, "{r:?} is too short to read");
        }
    }

    #[test]
    fn a_placement_lists_only_what_moves_the_part() {
        let doc = crate::tools::instrument_doc::load(
            "return { model = synth.VA, transpose = 7, pin = 440, delay = 30 }",
        )
        .unwrap();
        assert_eq!(placement_text(&doc.first), "+7.0st  pin A4 440  delay 30ms");
        let plain = crate::tools::instrument_doc::load("return {}").unwrap();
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
}

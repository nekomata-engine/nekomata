//! The selected part's tab, its **sections**: each one's frame, name,
//! choices and drawing, then every encoder and padlock. [`layout`] says
//! where each goes and [`instrument_sections`] which encoders there are.
//!
//! [`layout`]: super::layout
//! [`instrument_sections`]: super::super::instrument_sections

use super::super::encoder::{self, Small};
use super::super::instrument_doc::{
    self, Command, Document, Field, LEVEL_SLOT, ModChoice, PartDoc, Word,
};
use super::super::instrument_roll::Lock;
use super::super::instrument_sections::{Section, View};
use super::super::theme;
use super::drawings::{WAVE_COLUMNS, draw_modulator, draw_padlock, draw_wave};
use super::layout::*;
use super::{Picker, State, enabled};
use crate::modulator::{
    DEFAULT_LFO_HZ, LFO_SYNC_CONSTS, LfoRate, LfoShape, MOD_SLOTS, ModDest, ModKind, ModShape,
};
use crate::plaits::{FilterType, Model, dx7};
use crate::sample::PlayMode;
use sola_raylib::prelude::*;

const TEXT_SIZE: f32 = crate::font::MONOGRAM_SIZE as f32 * 2.0;

/// Draws the part's tab and its controls, whose edits go to
/// [`State::pending`].
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, doc: &Document) {
    let at = doc.at();
    let part = doc.patch().part(at.part);
    d.draw_rectangle_lines_ex(BODY, 1.0, theme::ACCENT);
    for s in Section::ALL {
        // The strip draws INSTRUMENT.
        if s != Section::Instrument {
            d.draw_rectangle_lines_ex(section(s), 1.0, theme::BORDER);
            text(d, font, s.name(), section_title(s), theme::ACCENT);
        }
    }
    draw_source(d, font, state, part);
    draw_pitch_filter_and_gate(d, state, part);
    draw_slots(d, state, part, at.slot);
    draw_selected_modulator(d, font, state, part, at.slot);
}

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, at: Vector2, color: Color) {
    d.draw_text_ex(font, s, at, TEXT_SIZE, 0.0, color);
}

/// Every encoder on the page, the strip's too, with its name and value.
/// `selected` is the field of the one the keys turn.
pub(super) fn draw_knobs(
    d: &mut RaylibDrawHandle,
    font: &Font,
    doc: &Document,
    selected: Option<Field>,
) {
    let view = View::of(doc);
    for (field, center) in knobs(&view) {
        let value = cut(&value_text(doc, field), VALUE_LETTERS);
        let n = doc.patch().knob_n(doc.at(), field);
        let small = Small {
            name: field.label(),
            value: view.turns(field).then_some((n, value.as_str())),
            color: field.color(),
            selected: selected == Some(field),
        };
        encoder::draw_small(d, font, center, &small);
    }
}

/// How many letters fit under an encoder.
const VALUE_LETTERS: usize = 11;

/// `field`'s value as the editor shows it: for harmonics that pick a chord
/// or a word, its name.
pub(super) fn value_text(doc: &Document, field: Field) -> String {
    let at = doc.at();
    let choice = match field {
        Field::Harmonics => doc.patch().part(at.part).harmonics_choice(),
        _ => None,
    };
    choice.unwrap_or_else(|| field.format(doc.patch().get_at(at, field)))
}

/// Every padlock the part shows.
pub(super) fn draw_locks(d: &mut RaylibDrawHandle, font: &Font, doc: &Document) {
    for (lock, r) in lock_spots(doc) {
        draw_padlock(d, r, doc.is_locked(lock));
        if lock == Lock::PitchAmount && inside_pitch(r) {
            let r = new_envelope_label();
            let (at, size) = (Vector2::new(r.x, r.y), TEXT_SIZE / 2.0);
            d.draw_text_ex(font, NEW_ENVELOPE, at, size, 0.0, theme::TEXT_MUTED);
        }
    }
}

fn inside_pitch(r: Rectangle) -> bool {
    section(Section::Pitch).check_collision_recs(&r)
}

/// SOURCE: the model or sample, then the DX7 voice of a 6-op FM part, the
/// words of a speech part, or a sample part's play mode and waveform.
fn draw_source(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, part: &PartDoc) {
    let source = match &part.sample {
        Some(stem) => opens(format!("SAMPLE {stem}"), source_button()),
        None => format!("{} ...", part.model.lua_name()),
    };
    if d.gui_button(source_button(), &source) {
        state.open_picker(Picker::Source);
    }
    if let Some(stem) = &part.sample {
        let modes = PlayMode::LUA_CONSTS;
        let labels = modes.iter().map(|(name, _, _)| name.replace('_', " "));
        let now = modes.iter().position(|(_, _, m)| *m == part.play_mode);
        if let Some(i) = combo(d, play_mode_combo(), labels, now) {
            state.pending.push(Command::SetPlayMode(modes[i].2));
        }
        let wave = match &mut state.samples {
            Some(samples) => samples.waveform(stem, WAVE_COLUMNS),
            None => Err("samples live in a project's sfx/ folder".into()),
        };
        draw_wave(d, font, part, wave, waveform());
        return;
    }
    if part.model == Model::Speech
        && d.gui_button(source_choice(), &words_label(part.words.as_deref()))
    {
        state.project_words =
            instrument_doc::project_words(state.files.kind_mut().project.as_deref());
        state.open_picker(Picker::Words);
    }
    if part.model == Model::SixOp {
        let name = dx7::voice(part.dx7).name();
        if d.gui_button(source_choice(), &format!("DX7 {name} ...")) {
            state.open_picker(Picker::Dx7);
        }
    }
}

/// The label of button `r`, which opens a list: `text` and dots, or as much
/// of it as fits.
fn opens(text: String, r: Rectangle) -> String {
    cut(&format!("{text} ..."), letters(r))
}

/// The words button's label: the part's words when they fit, else the first
/// and how many more there are.
fn words_label(words: Option<&[Word]>) -> String {
    let room = letters(source_choice()) - " ...".len();
    let labels: Vec<String> = words.unwrap_or_default().iter().map(Word::label).collect();
    let all = labels.join(", ");
    match labels.as_slice() {
        [] => "WORDS: vowels ...".to_string(),
        [first, rest @ ..] if !rest.is_empty() && all.len() > room => {
            let more = format!(" +{}", rest.len());
            format!("{}{more} ...", cut(first, room - more.len()))
        }
        _ => opens(all, source_choice()),
    }
}

/// The choices beside PITCH, FILTER and LOW-PASS GATE.
fn draw_pitch_filter_and_gate(d: &mut RaylibDrawHandle, state: &mut State, part: &PartDoc) {
    let was = part.pin.is_some();
    let mut pin = was;
    d.gui_toggle(pin_toggle(), "PIN", &mut pin);
    if pin != was {
        state.pending.push(Command::SetPinned(pin));
    }
    let now = filter_index(part.filter);
    if let Some(i) = combo(d, filter_combo(), filter_labels(), Some(now)) {
        state.pending.push(Command::SetFilter(filter_at(i)));
    }
    let mut gate = part.low_pass_gate;
    d.gui_toggle(gate_toggle(), if gate { "ON" } else { "OFF" }, &mut gate);
    if gate != part.low_pass_gate {
        state.pending.push(Command::SetLowPassGate(gate));
    }
}

/// The modulators' slots, each named after what it moves, and add and
/// remove. The level envelope has no Remove.
fn draw_slots(d: &mut RaylibDrawHandle, state: &mut State, part: &PartDoc, slot: usize) {
    let mods = part.mods.iter().flat_map(|mods| mods.iter());
    let names: Vec<&str> = mods.map(|m| dest_name(m.dest)).collect();
    for (i, name) in names.iter().enumerate() {
        let mut on = i == slot;
        d.gui_toggle(mod_slot(i), &format!("{} {name}", i + 1), &mut on);
        if on && i != slot {
            state.pending.push(Command::SelectMod(i));
        }
    }
    enabled(d, names.len() < MOD_SLOTS, |d| {
        for (r, label, choice) in [
            (add_envelope(), "+ENV", ModChoice::Envelope(ModShape::Ahd)),
            (add_lfo(), "+LFO", ModChoice::Lfo),
        ] {
            if d.gui_button(r, label) {
                state.pending.push(Command::AddMod(choice));
            }
        }
    });
    if slot != LEVEL_SLOT && d.gui_button(remove_mod(), "Remove") {
        state.pending.push(Command::RemoveMod);
    }
}

/// The selected modulator's kind and destination, an LFO's shape and sync,
/// and its drawing. The level envelope's destination is locked, and its
/// kind is only a shape.
fn draw_selected_modulator(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &mut State,
    part: &PartDoc,
    slot: usize,
) {
    let Some(m) = part.modulator(slot) else {
        return;
    };
    let choices: Vec<ModChoice> = ModChoice::ALL
        .into_iter()
        .filter(|c| slot != LEVEL_SLOT || *c != ModChoice::Lfo)
        .collect();
    let labels = choices.iter().map(|c| match c {
        ModChoice::Envelope(shape) => shape.lua_const().0.to_string(),
        ModChoice::Lfo => "LFO".to_string(),
    });
    let now = choices.iter().position(|c| *c == ModChoice::of(m));
    if let Some(i) = combo(d, kind_combo(), labels, now) {
        state.pending.push(Command::SetModKind(choices[i]));
    }

    let dests = part.mod_dests();
    let labels = dests.iter().map(|dest| dest_name(*dest).to_string());
    let now = dests.iter().position(|dest| *dest == m.dest);
    let picked = match slot {
        // One destination, so a plain label in place of a combo box.
        LEVEL_SLOT => {
            enabled(d, false, |d| {
                d.gui_button(dest_combo(), dest_name(m.dest));
            });
            None
        }
        _ => combo(d, dest_combo(), labels, now),
    };
    if let Some(i) = picked {
        state.pending.push(Command::SetModDest(dests[i]));
    }

    draw_modulator(d, m, mod_drawing());

    let ModKind::Lfo { shape, rate } = m.kind else {
        return;
    };
    for (r, name) in [(lfo_shape_combo(), "shape"), (sync_combo(), "sync")] {
        text(d, font, name, combo_label(r), theme::TEXT_MUTED);
    }
    let shapes = LfoShape::LUA_CONSTS;
    let labels = shapes.iter().map(|(name, _, _)| {
        let name = name.trim_start_matches("LFO_");
        name.replace('_', " ")
    });
    let now = shapes.iter().position(|(_, _, s)| *s == shape);
    if let Some(i) = combo(d, lfo_shape_combo(), labels, now) {
        state.pending.push(Command::SetLfoShape(shapes[i].2));
    }
    if let Some(i) = combo(d, sync_combo(), sync_labels(), Some(sync_index(rate))) {
        state.pending.push(Command::SetLfoRate(sync_at(i)));
    }
}

/// A combo box of `labels` in `r` showing entry `now`; returns the entry a
/// click changed it to.
fn combo(
    d: &mut RaylibDrawHandle,
    r: Rectangle,
    labels: impl IntoIterator<Item = String>,
    now: Option<usize>,
) -> Option<usize> {
    let labels: Vec<String> = labels.into_iter().collect();
    let before = now.unwrap_or(0) as i32;
    let mut active = before;
    let count = GuiComboBoxProperty::COMBO_BUTTON_WIDTH;
    let width = d.gui_get_style(GuiControl::COMBOBOX, count);
    d.gui_set_style(GuiControl::COMBOBOX, count, COMBO_COUNT_W as i32);
    d.gui_combo_box(r, &labels.join(";"), &mut active);
    d.gui_set_style(GuiControl::COMBOBOX, count, width);
    let picked = usize::try_from(active).ok()?;
    (active != before && picked < labels.len()).then_some(picked)
}

/// A destination's name: its constant's.
fn dest_name(dest: ModDest) -> &'static str {
    ModDest::LUA_CONSTS
        .iter()
        .find(|(_, _, d)| *d == dest)
        .map_or("?", |(name, _, _)| name)
}

/// The filter combo box's labels: OFF, then each filter type.
fn filter_labels() -> Vec<String> {
    let types = FilterType::LUA_CONSTS.iter().map(|(name, _)| *name);
    std::iter::once("OFF")
        .chain(types)
        .map(String::from)
        .collect()
}

fn filter_index(filter: Option<FilterType>) -> usize {
    filter.map_or(0, |f| f as usize + 1)
}

fn filter_at(index: usize) -> Option<FilterType> {
    FilterType::from_i32(index as i32 - 1)
}

/// The sync combo box's labels: HZ, then each beat division.
fn sync_labels() -> Vec<String> {
    let divisions = LFO_SYNC_CONSTS
        .iter()
        .map(|(name, _, _)| name.trim_start_matches("SYNC_"));
    std::iter::once("HZ")
        .chain(divisions)
        .map(String::from)
        .collect()
}

fn sync_index(rate: LfoRate) -> usize {
    match rate {
        LfoRate::Hz(_) => 0,
        LfoRate::Beats(beats) => LFO_SYNC_CONSTS
            .iter()
            .position(|(_, _, b)| *b == beats)
            .map_or(0, |i| i + 1),
    }
}

/// The rate the sync combo box's entry `index` sets; HZ starts at the
/// reader's default rate.
fn sync_at(index: usize) -> LfoRate {
    index
        .checked_sub(1)
        .and_then(|i| LFO_SYNC_CONSTS.get(i))
        .map_or(LfoRate::Hz(DEFAULT_LFO_HZ), |(_, _, beats)| {
            LfoRate::Beats(*beats)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::instrument_doc::open_in;

    fn word(name: &str) -> Word {
        Word {
            link: Some(name.into()),
            hex: String::new(),
        }
    }

    #[test]
    fn the_words_button_names_the_words_that_fit() {
        assert_eq!(words_label(None), "WORDS: vowels ...");
        let [ready, go] = ["ready", "go"].map(word);
        assert_eq!(words_label(Some(std::slice::from_ref(&ready))), "ready ...");
        assert_eq!(words_label(Some(&[ready, go.clone()])), "ready, go ...");
        let long = ["congratulations", "you_won", "the_game"].map(word);
        assert_eq!(words_label(Some(&long)), "congratulat.. +2 ...");
        for words in [&long[..1], &long[..2], &long[..]] {
            let label = words_label(Some(words));
            assert!(label.len() <= letters(source_choice()), "{label}");
        }
    }

    #[test]
    fn harmonics_that_pick_a_chord_show_its_name() {
        let doc = |text| Document::new(open_in(text, None).unwrap());
        let chords = doc("return { model = synth.CHORDS, harmonics = 0 }");
        assert_eq!(
            value_text(&chords, Field::Harmonics),
            crate::plaits::CHORD_NAMES[0]
        );
        let va = doc("return { model = synth.VA, harmonics = 0.25 }");
        assert_eq!(value_text(&va, Field::Harmonics), "0.25");
    }

    #[test]
    fn every_chord_s_name_fits_under_its_encoder() {
        for name in crate::plaits::CHORD_NAMES {
            assert!(name.len() <= VALUE_LETTERS, "{name}");
        }
    }

    #[test]
    fn the_filter_combo_maps_off_and_every_filter_type() {
        assert_eq!(
            filter_labels(),
            ["OFF", "LOWPASS", "HIGHPASS", "BANDPASS", "NOTCH"]
        );
        assert_eq!(filter_at(filter_index(None)), None);
        for (_, v) in FilterType::LUA_CONSTS {
            let f = FilterType::from_i32(*v);
            assert_eq!(filter_at(filter_index(f)), f);
        }
    }

    #[test]
    fn the_sync_combo_maps_hz_and_every_division() {
        assert_eq!(sync_labels()[..4], ["HZ", "4_1", "2_1", "1_1"]);
        assert_eq!(sync_index(LfoRate::Hz(3.0)), 0);
        assert_eq!(sync_at(0), LfoRate::Hz(DEFAULT_LFO_HZ));
        for (_, _, beats) in LFO_SYNC_CONSTS {
            let rate = LfoRate::Beats(*beats);
            assert_eq!(sync_at(sync_index(rate)), rate);
        }
    }
}

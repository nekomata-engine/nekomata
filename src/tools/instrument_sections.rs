//! The **sections** of the instrument editor: which fields each one's
//! encoders turn for the selected part ([`View`]), which of them are greyed
//! out, and which encoder the keys have selected. INSTRUMENT holds what
//! belongs to the whole instrument, the others the selected part's settings.
//! No raylib, so the mapping is tested here and the Instruments tab only
//! draws it.

use super::instrument_doc::{Document, Field};
use crate::modulator::{LfoRate, ModKind, ModShape};

/// A named group of settings (`GLOSSARY.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    /// The whole instrument, the reverb and delay send levels (ADR 0027)
    /// last.
    Instrument,
    /// The part's model or sample.
    Source,
    Pitch,
    Filter,
    /// The part's low-pass gate.
    Gate,
    Output,
    /// The selected modulator.
    Modulators,
}

/// What the selected part shows the encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct View {
    pub filter: bool,
    pub gate: bool,
    pub pinned: bool,
    /// The part plays a sample: it has no model controls and no aux.
    pub sample: bool,
    /// The part is one of two, so it has a pan of its own (ADR 0032).
    pub paired: bool,
    /// The selected modulator, if the slot holds one.
    pub modulator: Option<ModView>,
}

/// What the selected modulator is, as far as its encoders go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModView {
    Envelope(ModShape),
    /// An LFO; `synced` when its rate is a beat division.
    Lfo {
        synced: bool,
    },
}

impl View {
    /// The selected part of `doc`.
    pub(crate) fn of(doc: &Document) -> Self {
        let at = doc.at();
        let part = doc.patch().part(at.part);
        let modulator = part.modulator(at.slot).map(|m| match m.kind {
            ModKind::Envelope { shape, .. } => ModView::Envelope(shape),
            ModKind::Lfo { rate, .. } => ModView::Lfo {
                synced: matches!(rate, LfoRate::Beats(_)),
            },
        });
        View {
            filter: part.filter.is_some(),
            gate: part.low_pass_gate,
            pinned: part.pin.is_some(),
            sample: part.sample.is_some(),
            paired: doc.patch().part_count() == 2,
            modulator,
        }
    }

    /// Whether `field`'s encoder turns. One that doesn't is greyed out in
    /// its place: a filter's, gate's or pin's that is off, and a synced
    /// LFO's rate.
    pub(crate) fn turns(&self, field: Field) -> bool {
        match field {
            Field::Cutoff | Field::Resonance => self.filter,
            Field::GateDecay | Field::GateColor => self.gate,
            Field::Pin => self.pinned,
            Field::ModRate => self.modulator != Some(ModView::Lfo { synced: true }),
            _ => true,
        }
    }
}

impl Section {
    /// Every section, in Tab order.
    pub(crate) const ALL: [Section; 7] = [
        Section::Instrument,
        Section::Source,
        Section::Pitch,
        Section::Filter,
        Section::Gate,
        Section::Output,
        Section::Modulators,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Section::Instrument => "INSTRUMENT",
            Section::Source => "SOURCE",
            Section::Pitch => "PITCH",
            Section::Filter => "FILTER",
            Section::Gate => "LOW-PASS GATE",
            Section::Output => "OUTPUT",
            Section::Modulators => "MODULATORS",
        }
    }

    /// The fields of the section's encoders, left to right, for a part
    /// showing `view`, those greyed out included.
    pub(crate) fn fields(self, view: &View) -> &'static [Field] {
        use Field::*;
        match self {
            Section::Instrument => &[Freq, Volume, Pan, Reverb, DelaySend],
            // A sample part has no aux output to mix.
            Section::Source if view.sample => &[Start, LoopStart, Length, Slices, Degrade],
            Section::Source => &[Harmonics, Timbre, Morph, Aux, Degrade],
            Section::Pitch => &[Transpose, Detune, Pin],
            Section::Filter => &[Cutoff, Resonance],
            Section::Gate => &[GateDecay, GateColor],
            Section::Output if view.paired => &[Amp, PartPan, Delay],
            Section::Output => &[Amp, Delay],
            Section::Modulators => match view.modulator {
                Some(ModView::Envelope(ModShape::Adsr)) => &[
                    ModAmount, ModAttack, ModHold, ModDecay, ModSustain, ModRelease,
                ],
                Some(ModView::Envelope(_)) => &[ModAmount, ModAttack, ModHold, ModDecay],
                Some(ModView::Lfo { .. }) => &[ModAmount, ModRate],
                None => &[],
            },
        }
    }
}

/// Which encoder the keys have selected: a section and a place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    section: Section,
    /// The selected encoder, from 0. Kept when the section changes, so F2
    /// stays the second encoder.
    slot: usize,
}

impl Selection {
    /// SOURCE's first encoder.
    pub(crate) fn new() -> Self {
        Selection {
            section: Section::Source,
            slot: 0,
        }
    }

    /// Tab: the next section, wrapping.
    pub(crate) fn next_section(&mut self) {
        self.step_section(1);
    }

    /// Shift+Tab: the section before.
    pub(crate) fn previous_section(&mut self) {
        self.step_section(Section::ALL.len() - 1);
    }

    fn step_section(&mut self, by: usize) {
        let all = Section::ALL;
        let i = all.iter().position(|s| *s == self.section).unwrap_or(0);
        self.section = all[(i + by) % all.len()];
    }

    /// F1–F6: selects encoder `slot` (0-based) of the selected section; a
    /// slot it has no field in is ignored.
    pub(crate) fn select(&mut self, slot: usize, view: &View) {
        if slot < self.section.fields(view).len() {
            self.slot = slot;
        }
    }

    /// The mouse on `field`'s encoder: selects it.
    pub(crate) fn pick(&mut self, field: Field, view: &View) {
        for section in Section::ALL {
            if let Some(slot) = section.fields(view).iter().position(|f| *f == field) {
                *self = Selection { section, slot };
            }
        }
    }

    /// The field of the selected encoder, which may be greyed out
    /// ([`View::turns`]): the section's last when it has fewer encoders
    /// than the selected place.
    pub(crate) fn field(&self, view: &View) -> Option<Field> {
        let fields = self.section.fields(view);
        fields.get(self.slot).or(fields.last()).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::instrument_doc::{self, Command, apply};
    use Field::*;
    use Section::*;

    /// The view of the selected part after `commands` on `text`.
    fn view(text: &str, commands: &[Command]) -> View {
        let mut doc = instrument_doc::Document::new(instrument_doc::open_in(text, None).unwrap());
        for c in commands.iter().cloned() {
            doc = apply(doc, c);
        }
        View::of(&doc)
    }

    /// Every encoder of a part showing `view`, by section, and the greyed
    /// out ones.
    fn shown(view: &View) -> (Vec<&'static [Field]>, Vec<Field>) {
        let fields: Vec<&[Field]> = Section::ALL.iter().map(|s| s.fields(view)).collect();
        let grey = fields.iter().copied().flatten().copied();
        let grey = grey.filter(|f| !view.turns(*f)).collect();
        (fields, grey)
    }

    const STRIP: &[Field] = &[Freq, Volume, Pan, Reverb, DelaySend];
    const MODEL: &[Field] = &[Harmonics, Timbre, Morph, Aux, Degrade];
    const SAMPLE: &[Field] = &[Start, LoopStart, Length, Slices, Degrade];
    const PITCH: &[Field] = &[Transpose, Detune, Pin];
    const FILTER: &[Field] = &[Cutoff, Resonance];
    const GATE: &[Field] = &[GateDecay, GateColor];
    const ADSR: &[Field] = &[
        ModAmount, ModAttack, ModHold, ModDecay, ModSustain, ModRelease,
    ];
    const AHD: &[Field] = &[ModAmount, ModAttack, ModHold, ModDecay];

    #[test]
    fn a_plain_model_part_shows_every_section_with_what_is_off_greyed_out() {
        let (fields, grey) = shown(&view("return { model = synth.VA }", &[]));
        assert_eq!(
            fields,
            [STRIP, MODEL, PITCH, FILTER, GATE, &[Amp, Delay], AHD]
        );
        assert_eq!(grey, [Pin, Cutoff, Resonance, GateDecay, GateColor]);
    }

    #[test]
    fn a_filter_a_gate_and_a_pin_that_are_on_turn_in_the_same_places() {
        let on = view(
            "return { model = synth.VA, filter = synth.LOWPASS, low_pass_gate = true, \
             pin = 300, mods = { { shape = synth.ADSR } } }",
            &[],
        );
        let (fields, grey) = shown(&on);
        assert_eq!(
            fields,
            [STRIP, MODEL, PITCH, FILTER, GATE, &[Amp, Delay], ADSR]
        );
        assert_eq!(grey, []);
    }

    #[test]
    fn a_sample_part_shows_its_sample_s_controls_in_source() {
        let (fields, _) = shown(&view("return { sample = \"kick\" }", &[]));
        assert_eq!(
            fields,
            [STRIP, SAMPLE, PITCH, FILTER, GATE, &[Amp, Delay], ADSR]
        );
    }

    #[test]
    fn each_of_two_parts_has_a_pan_in_output() {
        let two = "return { parts = { { model = synth.VA }, { sample = \"kick\" } } }";
        for part in [0, 1] {
            let v = view(two, &[Command::SelectPart(part)]);
            assert_eq!(Output.fields(&v), [Amp, PartPan, Delay]);
        }
        let alone = view(two, &[Command::RemovePart]);
        assert_eq!(Output.fields(&alone), [Amp, Delay]);
    }

    #[test]
    fn modulators_shows_the_selected_one_s_encoders() {
        let text = "return { model = synth.VA, mods = { { shape = synth.DRUM }, \
                    { lfo = synth.LFO_SINE, rate = 3 }, \
                    { lfo = synth.LFO_SINE, sync = synth.SYNC_1_4 }, \
                    { shape = synth.ADSR, dest = synth.PITCH } } }";
        let on = |slot| view(text, &[Command::SelectMod(slot)]);
        assert_eq!(Modulators.fields(&on(0)), AHD);
        assert_eq!(Modulators.fields(&on(1)), [ModAmount, ModRate]);
        assert!(on(1).turns(ModRate));
        assert_eq!(Modulators.fields(&on(2)), [ModAmount, ModRate]);
        assert!(!on(2).turns(ModRate), "the beat sets a synced LFO's rate");
        assert_eq!(Modulators.fields(&on(3)), ADSR);
    }

    const TWO: &str = "return { parts = { { model = synth.VA, mods = { { shape = synth.ADSR } } }, \
                       { model = synth.VA } } }";

    /// The selected encoder's field after Tab `tabs` times and F`key`.
    fn after(tabs: usize, key: usize, view: &View) -> Option<Field> {
        let mut sel = Selection::new();
        for _ in 0..tabs {
            sel.next_section();
        }
        sel.select(key - 1, view);
        sel.field(view)
    }

    #[test]
    fn tab_and_the_f_keys_reach_every_encoder() {
        let v = view(TWO, &[]);
        // From SOURCE, where the editor starts, round to INSTRUMENT.
        let order = [
            MODEL,
            PITCH,
            FILTER,
            GATE,
            &[Amp, PartPan, Delay],
            ADSR,
            STRIP,
        ];
        for (tabs, fields) in order.into_iter().enumerate() {
            for (i, field) in fields.iter().enumerate() {
                assert_eq!(after(tabs, i + 1, &v), Some(*field));
            }
        }
        assert_eq!(after(7, 1, &v), Some(Harmonics), "and wraps");
    }

    #[test]
    fn shift_tab_goes_back() {
        let v = view(TWO, &[]);
        let mut sel = Selection::new();
        for first in [
            Freq, ModAmount, Amp, GateDecay, Cutoff, Transpose, Harmonics,
        ] {
            sel.previous_section();
            assert_eq!(sel.field(&v), Some(first));
        }
    }

    #[test]
    fn the_encoder_s_place_is_kept_across_sections() {
        let v = view(TWO, &[]);
        let mut sel = Selection::new();
        sel.select(2, &v);
        sel.next_section();
        assert_eq!(sel.field(&v), Some(Pin));
        sel.next_section();
        assert_eq!(sel.field(&v), Some(Resonance), "FILTER has two: its last");
        sel.select(4, &v);
        sel.next_section();
        sel.next_section();
        assert_eq!(sel.field(&v), Some(Delay), "F5 did nothing in FILTER");
    }

    #[test]
    fn the_mouse_selects_an_encoder_in_any_section() {
        let v = view(TWO, &[]);
        let mut sel = Selection::new();
        for field in [Reverb, Detune, Pan, PartPan, ModSustain] {
            sel.pick(field, &v);
            assert_eq!(sel.field(&v), Some(field));
        }
        sel.next_section();
        sel.select(0, &v);
        assert_eq!(sel.field(&v), Some(Freq), "Tab goes on from there");
    }

    #[test]
    fn the_selection_follows_a_change_of_source_and_modulator() {
        let v = view(TWO, &[]);
        let mut sel = Selection::new();
        sel.select(1, &v);
        let sampled = view(TWO, &[Command::SetSample("kick".into())]);
        assert_eq!(sel.field(&sampled), Some(LoopStart));
        sel.pick(ModRelease, &v);
        let ahd = view(TWO, &[Command::SelectPart(1)]);
        assert_eq!(sel.field(&ahd), Some(ModDecay), "AHD's last");
    }
}

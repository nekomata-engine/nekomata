//! Which fields the instrument editor's encoders turn, and which encoder the
//! keys have selected. The INSTRUMENT strip's ([`INSTRUMENT`]) always show.
//! Under it, four large encoders turn one bank of the selected part's
//! fields. A bank's fields depend on the selected part ([`View`]): a filter
//! and a low-pass gate add their controls, a sample part has a SAMPLE bank
//! in place of OSC and no aux, one of two parts has a pan beside its amp,
//! and the MOD banks turn the selected modulator. No raylib, so the mapping
//! is tested here and the Instruments tab only draws it.

use super::instrument_doc::{Document, Field};
use crate::modulator::{LfoRate, ModKind, ModShape};

/// The INSTRUMENT strip's fields, left to right: what belongs to the whole
/// instrument, the reverb and delay send levels (ADR 0027) last.
pub(crate) const INSTRUMENT: [Field; 5] = [
    Field::Freq,
    Field::Volume,
    Field::Pan,
    Field::Reverb,
    Field::DelaySend,
];

/// A set of the part's fields the four encoders control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bank {
    /// The part's model controls.
    Osc,
    /// A sample part's stretch and slices, in place of OSC.
    Sample,
    /// The part's placement: transpose, detune, delay, pin.
    Place,
    /// The part's filter, amp, pan (one of two parts), aux and degrade.
    Tone,
    /// The aux and degrade the filter and the pan leave TONE no room for.
    Tone2,
    /// The part's low-pass gate.
    Gate,
    /// The selected modulator.
    Mod,
    /// An ADSR modulator's hold and release.
    Mod2,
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
    /// Whether TONE's fields outnumber the encoders, so TONE 2 takes the
    /// last ones: with a filter, unless the part has no pan and no aux.
    fn tone_overflows(&self) -> bool {
        self.filter && (self.paired || !self.sample)
    }

    /// A part with no filter or gate, its level envelope of `shape`
    /// selected.
    #[cfg(test)]
    pub(crate) fn plain(shape: ModShape) -> Self {
        View {
            filter: false,
            gate: false,
            pinned: false,
            sample: false,
            paired: false,
            modulator: Some(ModView::Envelope(shape)),
        }
    }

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
}

impl Bank {
    /// The fields the encoders turn, left to right, for a part showing
    /// `view`.
    pub(crate) fn fields(self, view: &View) -> &'static [Field] {
        use Field::*;
        match self {
            Bank::Osc => &[Harmonics, Timbre, Morph],
            Bank::Sample => &[Start, LoopStart, Length, Slices],
            Bank::Place if view.pinned => &[Transpose, Detune, Delay, Pin],
            Bank::Place => &[Transpose, Detune, Delay],
            // A sample part has no aux output to mix.
            Bank::Tone if view.filter && view.paired => &[Cutoff, Resonance, Amp, PartPan],
            Bank::Tone if view.filter && view.sample => &[Cutoff, Resonance, Amp, Degrade],
            Bank::Tone if view.filter => &[Cutoff, Resonance, Amp, Aux],
            Bank::Tone if view.paired && view.sample => &[Amp, PartPan, Degrade],
            Bank::Tone if view.paired => &[Amp, PartPan, Aux, Degrade],
            Bank::Tone if view.sample => &[Amp, Degrade],
            Bank::Tone => &[Amp, Aux, Degrade],
            Bank::Tone2 if view.paired && !view.sample => &[Aux, Degrade],
            Bank::Tone2 => &[Degrade],
            Bank::Gate => &[GateDecay, GateColor],
            Bank::Mod => match view.modulator {
                Some(ModView::Envelope(ModShape::Adsr)) => {
                    &[ModAmount, ModAttack, ModDecay, ModSustain]
                }
                Some(ModView::Envelope(_)) => &[ModAmount, ModAttack, ModHold, ModDecay],
                Some(ModView::Lfo { synced: false }) => &[ModAmount, ModRate],
                Some(ModView::Lfo { synced: true }) | None => &[ModAmount],
            },
            Bank::Mod2 => &[ModHold, ModRelease],
        }
    }

    /// The screen drawing this bank drives, outlined while it shows.
    pub(crate) fn element(self) -> Element {
        match self {
            Bank::Osc | Bank::Sample | Bank::Tone | Bank::Tone2 | Bank::Gate => Element::Source,
            Bank::Mod | Bank::Mod2 => Element::Envelope,
            Bank::Place => Element::PitchCurve,
        }
    }

    /// The bank button's label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Bank::Osc => "OSC",
            Bank::Sample => "SAMPLE",
            Bank::Place => "PLACE",
            Bank::Tone => "TONE",
            Bank::Tone2 => "TONE 2",
            Bank::Gate => "GATE",
            Bank::Mod => "MOD",
            Bank::Mod2 => "MOD 2",
        }
    }
}

/// A drawing on the patch screen; the showing bank's is outlined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Element {
    /// The model's drawing.
    Source,
    Envelope,
    PitchCurve,
}

/// The banks a part showing `view` has, in Tab order.
pub(crate) fn banks(view: &View) -> Vec<Bank> {
    use Bank::*;
    // A sample part has its sample controls in place of model controls.
    let source = if view.sample { Sample } else { Osc };
    let mut list = vec![source, Place, Tone];
    if view.tone_overflows() {
        list.push(Tone2);
    }
    if view.gate {
        list.push(Gate);
    }
    if view.modulator.is_some() {
        list.push(Mod);
    }
    if view.modulator == Some(ModView::Envelope(ModShape::Adsr)) {
        list.push(Mod2);
    }
    list
}

/// Which bank is showing, and which encoder is selected: one of the bank's
/// or of the INSTRUMENT strip's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    /// Whether the selected encoder is in the strip, not the bank. The
    /// bank still shows.
    in_strip: bool,
    bank: Bank,
    /// The selected encoder, from 0. Kept when the section changes, so F2
    /// stays the second encoder.
    slot: usize,
}

impl Selection {
    /// OSC showing, its first encoder selected.
    pub(crate) fn new() -> Self {
        Selection {
            in_strip: false,
            bank: Bank::Osc,
            slot: 0,
        }
    }

    /// The bank showing for a part with `view`: a bank the part lacks
    /// shows as its nearest kin (TONE 2 as TONE, MOD 2 as MOD, OSC as
    /// SAMPLE on a sample part and back on a model part), else OSC or
    /// SAMPLE, else TONE.
    pub(crate) fn bank(&self, view: &View) -> Bank {
        let list = banks(view);
        let kin = match self.bank {
            Bank::Mod2 => Bank::Mod,
            Bank::Tone2 => Bank::Tone,
            Bank::Osc => Bank::Sample,
            Bank::Sample => Bank::Osc,
            other => other,
        };
        [self.bank, kin, Bank::Osc, Bank::Sample, Bank::Tone]
            .into_iter()
            .find(|b| list.contains(b))
            .expect("every part has a TONE bank")
    }

    /// Tab: the next section, the strip coming before the part's first
    /// bank, wrapping.
    pub(crate) fn next_section(&mut self, view: &View) {
        self.step_section(view, 1);
    }

    /// Shift+Tab: the section before.
    pub(crate) fn previous_section(&mut self, view: &View) {
        // The list is the banks and the strip: one less than its length
        // steps back one.
        self.step_section(view, banks(view).len());
    }

    fn step_section(&mut self, view: &View, by: usize) {
        let mut sections = vec![None];
        sections.extend(banks(view).into_iter().map(Some));
        let current = (!self.in_strip).then(|| self.bank(view));
        let i = sections.iter().position(|s| *s == current).unwrap_or(0);
        match sections[(i + by) % sections.len()] {
            Some(bank) => self.show(bank),
            None => self.in_strip = true,
        }
    }

    /// A bank button: shows `bank` and selects in it, keeping the encoder's
    /// place.
    pub(crate) fn show(&mut self, bank: Bank) {
        self.in_strip = false;
        self.bank = bank;
    }

    /// The fields of the section the selected encoder is in: the strip's,
    /// or the showing bank's.
    fn fields(&self, view: &View) -> &'static [Field] {
        if self.in_strip {
            &INSTRUMENT
        } else {
            self.bank(view).fields(view)
        }
    }

    /// F1–F5: selects encoder `slot` (0-based) of the selected section; a
    /// slot it has no field in is ignored.
    pub(crate) fn select(&mut self, slot: usize, view: &View) {
        if slot < self.fields(view).len() {
            self.slot = slot;
        }
    }

    /// The mouse on `field`'s encoder: selects it, in the strip or in the
    /// showing bank.
    pub(crate) fn pick(&mut self, field: Field, view: &View) {
        self.in_strip = INSTRUMENT.contains(&field);
        if let Some(slot) = self.fields(view).iter().position(|f| *f == field) {
            self.slot = slot;
        }
    }

    /// The field the selected encoder turns: the section's last when it
    /// has fewer encoders than the selected place.
    pub(crate) fn field(&self, view: &View) -> Option<Field> {
        let fields = self.fields(view);
        fields.get(self.slot).or(fields.last()).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::instrument_doc::{self, Command, apply};

    const SHAPES: [ModShape; 3] = [ModShape::Ahd, ModShape::Adsr, ModShape::Drum];

    fn plain(shape: ModShape) -> View {
        View::plain(shape)
    }

    #[test]
    fn osc_turns_the_model_controls_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Osc.fields(&plain(shape)),
                [Field::Harmonics, Field::Timbre, Field::Morph],
                "{shape:?}"
            );
        }
    }

    /// The strip's fields, as its encoders show them left to right.
    const STRIP: [Field; 5] = [
        Field::Freq,
        Field::Volume,
        Field::Pan,
        Field::Reverb,
        Field::DelaySend,
    ];

    #[test]
    fn f1_to_f5_select_the_strip_s_encoders_once_tab_reaches_it() {
        let ahd = plain(ModShape::Ahd);
        let mut sel = Selection::new();
        sel.select(4, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Harmonics), "OSC has no fifth");
        sel.previous_section(&ahd);
        for (slot, field) in STRIP.into_iter().enumerate() {
            sel.select(slot, &ahd);
            assert_eq!(sel.field(&ahd), Some(field));
        }
    }

    #[test]
    fn the_bank_under_the_strip_stays_while_the_strip_is_selected() {
        let ahd = plain(ModShape::Ahd);
        let mut sel = Selection::new();
        sel.show(Bank::Place);
        sel.pick(Field::Reverb, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Reverb));
        assert_eq!(sel.bank(&ahd), Bank::Place);
        sel.pick(Field::Detune, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Detune));
        sel.pick(Field::Pan, &ahd);
        sel.show(Bank::Tone);
        assert_eq!(
            sel.field(&ahd),
            Some(Field::Degrade),
            "a bank button leaves the strip"
        );
    }

    #[test]
    fn no_bank_turns_a_field_of_the_instrument() {
        let two = "return { parts = { { model = synth.VA, filter = synth.LOWPASS }, \
                   { model = synth.VA, mods = { { shape = synth.ADSR } } } } }";
        let mut views: Vec<View> = SHAPES.map(plain).into();
        views.extend([view(two, &[]), view(two, &[Command::SelectPart(1)])]);
        for v in views {
            for bank in banks(&v) {
                for field in bank.fields(&v) {
                    assert!(!STRIP.contains(field), "{bank:?} turns {field:?}");
                }
            }
        }
    }

    #[test]
    fn a_level_envelope_turns_on_mod_after_the_part_s_tone() {
        use Bank::*;
        for shape in [ModShape::Ahd, ModShape::Drum] {
            let v = plain(shape);
            assert_eq!(banks(&v), [Osc, Place, Tone, Mod]);
            assert_eq!(
                Mod.fields(&v),
                [
                    Field::ModAmount,
                    Field::ModAttack,
                    Field::ModHold,
                    Field::ModDecay
                ]
            );
        }
        let adsr = plain(ModShape::Adsr);
        assert_eq!(banks(&adsr), [Osc, Place, Tone, Mod, Mod2]);
    }

    /// The section `sel` has selected: a bank, or `None` for the strip.
    fn section(sel: &Selection, view: &View) -> Option<Bank> {
        (sel.fields(view) != STRIP).then(|| sel.bank(view))
    }

    #[test]
    fn tab_goes_through_the_strip_and_the_part_s_banks_and_shift_tab_back() {
        use Bank::*;
        let adsr = plain(ModShape::Adsr);
        let order = [Osc, Place, Tone, Mod, Mod2].map(Some);
        let mut sel = Selection::new();
        for bank in order {
            assert_eq!(section(&sel, &adsr), bank);
            sel.next_section(&adsr);
        }
        assert_eq!(section(&sel, &adsr), None, "the strip, after the last bank");
        sel.next_section(&adsr);
        assert_eq!(section(&sel, &adsr), Some(Osc));
        sel.previous_section(&adsr);
        assert_eq!(section(&sel, &adsr), None);
        for bank in order.into_iter().rev() {
            sel.previous_section(&adsr);
            assert_eq!(section(&sel, &adsr), bank);
        }
    }

    #[test]
    fn f_keys_select_an_encoder_that_stays_selected_across_banks() {
        let ahd = plain(ModShape::Ahd);
        let mut sel = Selection::new();
        assert_eq!(sel.field(&ahd), Some(Field::Harmonics));
        sel.select(2, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Morph));
        sel.next_section(&ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Delay));
    }

    #[test]
    fn a_bank_with_fewer_encoders_selects_its_last() {
        let adsr = plain(ModShape::Adsr);
        let mut sel = Selection::new();
        sel.select(2, &adsr);
        sel.show(Bank::Mod2);
        assert_eq!(sel.field(&adsr), Some(Field::ModRelease));
        sel.select(0, &adsr);
        sel.select(2, &adsr);
        assert_eq!(sel.field(&adsr), Some(Field::ModHold));
    }

    #[test]
    fn the_outline_follows_the_bank() {
        assert_eq!(Bank::Osc.element(), Element::Source);
        assert_eq!(Bank::Tone.element(), Element::Source);
        assert_eq!(Bank::Mod.element(), Element::Envelope);
        assert_eq!(Bank::Place.element(), Element::PitchCurve);
    }

    #[test]
    fn a_bank_button_shows_its_bank_and_keeps_the_encoder() {
        let ahd = plain(ModShape::Ahd);
        let mut sel = Selection::new();
        sel.select(1, &ahd);
        sel.show(Bank::Mod);
        assert_eq!(sel.bank(&ahd), Bank::Mod);
        assert_eq!(sel.field(&ahd), Some(Field::ModAttack));
    }

    /// The view of the selected part after `commands` on `text`.
    fn view(text: &str, commands: &[Command]) -> View {
        let mut doc = instrument_doc::Document::new(instrument_doc::open_in(text, None).unwrap());
        for c in commands.iter().cloned() {
            doc = apply(doc, c);
        }
        View::of(&doc)
    }

    const GATED_VA: &str = "return { model = synth.VA, filter = synth.LOWPASS, \
                            low_pass_gate = true, pin = 300, mods = { { shape = synth.ADSR } } }";

    #[test]
    fn a_model_part_shows_its_controls_tone_gate_and_modulators() {
        use Bank::*;
        let v = view(GATED_VA, &[]);
        assert_eq!(banks(&v), [Osc, Place, Tone, Tone2, Gate, Mod, Mod2]);
        assert_eq!(
            Osc.fields(&v),
            [Field::Harmonics, Field::Timbre, Field::Morph]
        );
        assert_eq!(
            Place.fields(&v),
            [Field::Transpose, Field::Detune, Field::Delay, Field::Pin]
        );
        assert_eq!(
            Tone.fields(&v),
            [Field::Cutoff, Field::Resonance, Field::Amp, Field::Aux]
        );
        assert_eq!(Gate.fields(&v), [Field::GateDecay, Field::GateColor]);
        assert_eq!(
            Mod.fields(&v),
            [
                Field::ModAmount,
                Field::ModAttack,
                Field::ModDecay,
                Field::ModSustain
            ]
        );
        assert_eq!(Mod2.fields(&v), [Field::ModHold, Field::ModRelease]);
    }

    #[test]
    fn the_bare_model_part_has_no_filter_gate_or_pin_encoders() {
        use Bank::*;
        let v = view("return { model = synth.VA }", &[]);
        assert_eq!(banks(&v), [Osc, Place, Tone, Mod]);
        assert_eq!(Tone.fields(&v), [Field::Amp, Field::Aux, Field::Degrade]);
        assert_eq!(
            Place.fields(&v),
            [Field::Transpose, Field::Detune, Field::Delay]
        );
    }

    #[test]
    fn one_of_two_parts_has_a_pan_beside_its_amp() {
        use Bank::*;
        let two = "return { parts = { { model = synth.VA }, { sample = \"kick\" } } }";
        let v = view(two, &[]);
        assert_eq!(
            Tone.fields(&v),
            [Field::Amp, Field::PartPan, Field::Aux, Field::Degrade]
        );
        assert_eq!(banks(&v), [Osc, Place, Tone, Mod]);
        let v = view(two, &[Command::SelectPart(1)]);
        assert_eq!(
            Tone.fields(&v),
            [Field::Amp, Field::PartPan, Field::Degrade]
        );
    }

    #[test]
    fn a_filtered_part_of_two_turns_its_aux_and_degrade_on_tone_2() {
        use Bank::*;
        let two = "return { parts = { { model = synth.VA, filter = synth.LOWPASS }, \
                   { sample = \"kick\", filter = synth.LOWPASS } } }";
        let toned = [Field::Cutoff, Field::Resonance, Field::Amp, Field::PartPan];
        let model = view(two, &[]);
        assert_eq!(banks(&model), [Osc, Place, Tone, Tone2, Mod]);
        assert_eq!(Tone.fields(&model), toned);
        assert_eq!(Tone2.fields(&model), [Field::Aux, Field::Degrade]);
        let sample = view(two, &[Command::SelectPart(1)]);
        assert_eq!(Tone.fields(&sample), toned);
        assert_eq!(Tone2.fields(&sample), [Field::Degrade]);

        // Without the filter, or the other part, TONE holds a sample
        // part's again.
        let mut sel = Selection::new();
        sel.show(Tone2);
        assert_eq!(sel.bank(&model), Tone2);
        for gone in [
            [Command::SelectPart(1), Command::SetFilter(None)],
            [Command::SelectPart(0), Command::RemovePart],
        ] {
            let v = view(two, &gone);
            assert_eq!(sel.bank(&v), Tone);
        }
    }

    #[test]
    fn a_filtered_model_part_alone_turns_its_degrade_on_tone_2() {
        use Bank::*;
        let v = view("return { model = synth.VA, filter = synth.LOWPASS }", &[]);
        assert_eq!(
            Tone.fields(&v),
            [Field::Cutoff, Field::Resonance, Field::Amp, Field::Aux]
        );
        assert_eq!(Tone2.fields(&v), [Field::Degrade]);
        assert!(banks(&v).contains(&Tone2));
    }

    #[test]
    fn an_lfo_shows_its_rate_unless_synced() {
        let hz = view(
            "return { model = synth.VA, mods = { { lfo = synth.LFO_SINE, rate = 3 } } }",
            &[Command::SelectMod(1)],
        );
        assert_eq!(Bank::Mod.fields(&hz), [Field::ModAmount, Field::ModRate]);
        let synced = view(
            "return { model = synth.VA, mods = { { lfo = synth.LFO_SINE, sync = synth.SYNC_1_4 } } }",
            &[Command::SelectMod(1)],
        );
        assert_eq!(Bank::Mod.fields(&synced), [Field::ModAmount]);
    }

    #[test]
    fn the_banks_follow_the_selected_part_and_modulator() {
        use Bank::*;
        let two = "return { parts = { { model = synth.SWARM }, \
                   { model = synth.VA, mods = { { shape = synth.AHD }, { lfo = synth.LFO_SINE } } } } }";
        assert_eq!(banks(&view(two, &[])), [Osc, Place, Tone, Mod]);

        let second = view(two, &[Command::SelectPart(1), Command::SelectMod(1)]);
        assert_eq!(second.modulator, Some(ModView::Lfo { synced: false }));
        assert_eq!(banks(&second), [Osc, Place, Tone, Mod]);
    }

    #[test]
    fn a_bank_the_part_lacks_shows_as_its_kin_or_osc() {
        let v = view(GATED_VA, &[]);
        let mut sel = Selection::new();
        sel.show(Bank::Mod2);
        let ahd_mods = view(
            "return { model = synth.VA, mods = { { shape = synth.AHD } } }",
            &[],
        );
        assert_eq!(sel.bank(&v), Bank::Mod2);
        assert_eq!(sel.bank(&ahd_mods), Bank::Mod);
        sel.show(Bank::Gate);
        assert_eq!(sel.bank(&ahd_mods), Bank::Osc);
    }

    #[test]
    fn a_sample_part_turns_its_sample_controls_where_a_model_turns_its_own() {
        use Bank::*;
        let v = view(
            "return { model = synth.VA, filter = synth.LOWPASS }",
            &[Command::SetSample("kick".into())],
        );
        assert_eq!(banks(&v), [Sample, Place, Tone, Mod, Mod2]);
        assert_eq!(
            Sample.fields(&v),
            [Field::Start, Field::LoopStart, Field::Length, Field::Slices]
        );
        // Degrade in place of the aux a sample part lacks.
        assert_eq!(
            Tone.fields(&v),
            [Field::Cutoff, Field::Resonance, Field::Amp, Field::Degrade]
        );
        assert_eq!(Sample.element(), Element::Source);
        assert_eq!(Sample.label(), "SAMPLE");
        // Opening on OSC, or leaving a model part on it, shows SAMPLE,
        // and leaving a sample part on SAMPLE shows OSC.
        assert_eq!(Selection::new().bank(&v), Sample);
        let mut on_sample = Selection::new();
        on_sample.show(Sample);
        assert_eq!(on_sample.bank(&plain(ModShape::Ahd)), Osc);
        let back = view(
            "return { sample = \"kick\" }",
            &[Command::SetModel(crate::plaits::Model::Va)],
        );
        assert!(banks(&back).contains(&Osc));
        assert!(!banks(&back).contains(&Sample));
        assert_eq!(Tone.fields(&back), [Field::Amp, Field::Aux, Field::Degrade]);
    }
}

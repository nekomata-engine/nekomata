//! The instrument editor's encoder banks: which four fields the encoders
//! turn. A bank's fields depend on the selected part ([`View`]): a filter
//! and a low-pass gate add their controls, a sample part has a SAMPLE bank
//! in place of OSC and no aux, one of two parts has a pan
//! beside its amp, and a flat envelope has ENV
//! and PITCH banks where a `mods` list has MOD banks for the selected
//! modulator. No raylib, so the mapping is tested here and the
//! Instruments tab only draws it.

use super::instrument_doc::{Document, Field};
use crate::modulator::{LfoRate, ModKind, ModShape};

/// A set of fields the four encoders control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bank {
    /// The instrument's pitch and volume.
    Inst,
    /// The instrument's reverb and delay send levels (ADR 0027).
    Send,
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
    Env,
    Env2,
    Pitch,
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
    /// The flat envelope's shape, or `None` when the part uses `mods`.
    pub flat: Option<ModShape>,
    /// The selected modulator, when the part uses `mods` and has one.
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

    /// A part with no filter or gate and a flat envelope of `shape`.
    #[cfg(test)]
    pub(crate) fn flat(shape: ModShape) -> Self {
        View {
            filter: false,
            gate: false,
            pinned: false,
            sample: false,
            paired: false,
            flat: Some(shape),
            modulator: None,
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
            flat: part.mods.is_none().then_some(part.shape),
            modulator,
        }
    }
}

impl Bank {
    /// The fields the encoders turn, left to right, for a part showing
    /// `view`. Repeated fields (`volume`, `freq`) fill spare slots; every
    /// copy edits the same value.
    pub(crate) fn fields(self, view: &View) -> &'static [Field] {
        use Field::*;
        match self {
            Bank::Inst => &[Freq, Volume, Pan],
            Bank::Send => &[Reverb, DelaySend],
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
            Bank::Env => match view.flat {
                Some(ModShape::Adsr) => &[Attack, Decay, Sustain, Release],
                _ => &[Attack, Hold, Decay, Volume],
            },
            Bank::Env2 => &[Hold, Volume],
            Bank::Pitch => &[Slide, SlideMs, Freq, Volume],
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
            // The sends have no drawing of their own; their levels act on
            // the note as it plays and rings out, which the envelope shows.
            Bank::Send | Bank::Env | Bank::Env2 | Bank::Mod | Bank::Mod2 => Element::Envelope,
            Bank::Inst | Bank::Place | Bank::Pitch => Element::PitchCurve,
        }
    }

    /// The bank button's label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Bank::Inst => "INST",
            Bank::Send => "SEND",
            Bank::Osc => "OSC",
            Bank::Sample => "SAMPLE",
            Bank::Place => "PLACE",
            Bank::Tone => "TONE",
            Bank::Tone2 => "TONE 2",
            Bank::Gate => "GATE",
            Bank::Env => "ENV",
            Bank::Env2 => "ENV 2",
            Bank::Pitch => "PITCH",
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
    let mut list = vec![Inst, Send];
    // A sample part has its sample controls in place of model controls.
    list.push(if view.sample { Sample } else { Osc });
    list.extend([Place, Tone]);
    if view.tone_overflows() {
        list.push(Tone2);
    }
    if view.gate {
        list.push(Gate);
    }
    match view.flat {
        Some(shape) => {
            list.push(Env);
            if shape == ModShape::Adsr {
                list.push(Env2);
            }
            list.push(Pitch);
        }
        None => {
            if view.modulator.is_some() {
                list.push(Mod);
            }
            if view.modulator == Some(ModView::Envelope(ModShape::Adsr)) {
                list.push(Mod2);
            }
        }
    }
    list
}

/// Which bank is showing and which encoder is selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    bank: Bank,
    /// The selected encoder, 0 to 3. Kept when the bank changes, so F2
    /// stays the second encoder.
    slot: usize,
}

impl Selection {
    /// OSC showing, the first encoder selected.
    pub(crate) fn new() -> Self {
        Selection {
            bank: Bank::Osc,
            slot: 0,
        }
    }

    /// The bank showing for a part with `view`: a bank the part lacks
    /// shows as its nearest kin (TONE 2 as TONE, ENV 2 as ENV, the
    /// flat envelope's banks as MOD with `mods`, MOD 2 as MOD, OSC as
    /// SAMPLE on a sample part and back on a model part), else OSC or
    /// SAMPLE, else TONE.
    pub(crate) fn bank(&self, view: &View) -> Bank {
        let list = banks(view);
        let kin = match self.bank {
            // A roll gives a flat part a `mods` list.
            Bank::Env | Bank::Env2 | Bank::Pitch if view.flat.is_none() => Bank::Mod,
            Bank::Env2 | Bank::Pitch => Bank::Env,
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

    /// Tab: the part's next bank, wrapping.
    pub(crate) fn next_bank(&mut self, view: &View) {
        let list = banks(view);
        let current = self.bank(view);
        let i = list.iter().position(|b| *b == current).unwrap_or(0);
        self.bank = list[(i + 1) % list.len()];
    }

    /// A bank button: shows `bank`, keeping the selected encoder.
    pub(crate) fn show(&mut self, bank: Bank) {
        self.bank = bank;
    }

    /// F1–F4: selects encoder `slot` (0-based) of the showing bank; a slot
    /// the bank has no field in is ignored.
    pub(crate) fn select(&mut self, slot: usize, view: &View) {
        if slot < self.bank(view).fields(view).len() {
            self.slot = slot;
        }
    }

    /// The selected encoder's slot, kept within the showing bank.
    pub(crate) fn slot(&self, view: &View) -> usize {
        let len = self.bank(view).fields(view).len();
        self.slot.min(len.saturating_sub(1))
    }

    /// The field the selected encoder turns.
    pub(crate) fn field(&self, view: &View) -> Option<Field> {
        self.bank(view).fields(view).get(self.slot(view)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::instrument_doc::{self, Command, apply};

    const SHAPES: [ModShape; 3] = [ModShape::Ahd, ModShape::Adsr, ModShape::Drum];

    fn flat(shape: ModShape) -> View {
        View::flat(shape)
    }

    #[test]
    fn osc_turns_the_model_controls_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Osc.fields(&flat(shape)),
                [Field::Harmonics, Field::Timbre, Field::Morph],
                "{shape:?}"
            );
        }
    }

    #[test]
    fn every_part_has_the_instrument_s_send_knobs_after_inst() {
        for shape in SHAPES {
            let v = flat(shape);
            assert_eq!(banks(&v)[..2], [Bank::Inst, Bank::Send], "{shape:?}");
            assert_eq!(Bank::Send.fields(&v), [Field::Reverb, Field::DelaySend]);
        }
        let mods = view(GATED_VA, &[]);
        assert_eq!(banks(&mods)[..2], [Bank::Inst, Bank::Send]);
        assert_eq!(Bank::Send.label(), "SEND");
    }

    #[test]
    fn env_turns_attack_hold_decay_volume_for_ahd_and_drum() {
        for shape in [ModShape::Ahd, ModShape::Drum] {
            assert_eq!(
                Bank::Env.fields(&flat(shape)),
                [Field::Attack, Field::Hold, Field::Decay, Field::Volume],
                "{shape:?}"
            );
        }
    }

    #[test]
    fn env_turns_attack_decay_sustain_release_for_adsr() {
        assert_eq!(
            Bank::Env.fields(&flat(ModShape::Adsr)),
            [Field::Attack, Field::Decay, Field::Sustain, Field::Release]
        );
    }

    #[test]
    fn env_2_turns_hold_and_volume() {
        assert_eq!(
            Bank::Env2.fields(&flat(ModShape::Adsr)),
            [Field::Hold, Field::Volume]
        );
    }

    #[test]
    fn a_flat_part_has_the_envelope_banks_after_its_tone() {
        use Bank::*;
        assert_eq!(
            banks(&flat(ModShape::Adsr)),
            [Inst, Send, Osc, Place, Tone, Env, Env2, Pitch]
        );
        assert_eq!(
            banks(&flat(ModShape::Ahd)),
            [Inst, Send, Osc, Place, Tone, Env, Pitch]
        );
        assert_eq!(
            banks(&flat(ModShape::Drum)),
            [Inst, Send, Osc, Place, Tone, Env, Pitch]
        );
    }

    #[test]
    fn tab_cycles_the_part_s_banks_and_wraps() {
        let adsr = flat(ModShape::Adsr);
        let mut sel = Selection::new();
        let mut seen = vec![sel.bank(&adsr)];
        for _ in 0..8 {
            sel.next_bank(&adsr);
            seen.push(sel.bank(&adsr));
        }
        use Bank::*;
        assert_eq!(seen, [Osc, Place, Tone, Env, Env2, Pitch, Inst, Send, Osc]);
    }

    #[test]
    fn leaving_adsr_on_env_2_shows_env_and_tab_goes_on_to_pitch() {
        let mut sel = Selection::new();
        sel.show(Bank::Env2);
        let ahd = flat(ModShape::Ahd);
        assert_eq!(sel.bank(&ahd), Bank::Env);
        sel.next_bank(&ahd);
        assert_eq!(sel.bank(&ahd), Bank::Pitch);
    }

    #[test]
    fn f_keys_select_an_encoder_that_stays_selected_across_banks() {
        let ahd = flat(ModShape::Ahd);
        let mut sel = Selection::new();
        assert_eq!(sel.field(&ahd), Some(Field::Harmonics));
        sel.select(2, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Morph));
        sel.next_bank(&ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Delay));
    }

    #[test]
    fn env_2_has_no_third_or_fourth_encoder() {
        let adsr = flat(ModShape::Adsr);
        let mut sel = Selection::new();
        sel.select(2, &adsr);
        sel.show(Bank::Env2);
        assert_eq!(sel.field(&adsr), Some(Field::Volume));
        sel.select(0, &adsr);
        sel.select(2, &adsr);
        assert_eq!(sel.field(&adsr), Some(Field::Hold));
    }

    #[test]
    fn the_outline_follows_the_bank() {
        assert_eq!(Bank::Osc.element(), Element::Source);
        assert_eq!(Bank::Tone.element(), Element::Source);
        assert_eq!(Bank::Env.element(), Element::Envelope);
        assert_eq!(Bank::Mod.element(), Element::Envelope);
        assert_eq!(Bank::Pitch.element(), Element::PitchCurve);
        assert_eq!(Bank::Place.element(), Element::PitchCurve);
    }

    #[test]
    fn a_bank_button_shows_its_bank_and_keeps_the_encoder() {
        let ahd = flat(ModShape::Ahd);
        let mut sel = Selection::new();
        sel.select(1, &ahd);
        sel.show(Bank::Pitch);
        assert_eq!(sel.bank(&ahd), Bank::Pitch);
        assert_eq!(sel.field(&ahd), Some(Field::SlideMs));
    }

    /// The view of the selected part after `commands` on `text`.
    fn view(text: &str, commands: &[Command]) -> View {
        let mut doc = instrument_doc::Document::new(instrument_doc::load(text).unwrap());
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
        assert_eq!(
            banks(&v),
            [Inst, Send, Osc, Place, Tone, Tone2, Gate, Mod, Mod2]
        );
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
        assert_eq!(Inst.fields(&v), [Field::Freq, Field::Volume, Field::Pan]);
    }

    #[test]
    fn the_bare_model_part_has_no_filter_gate_or_pin_encoders() {
        use Bank::*;
        let v = view("return { model = synth.VA }", &[]);
        assert_eq!(banks(&v), [Inst, Send, Osc, Place, Tone, Env, Pitch]);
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
        assert_eq!(banks(&v), [Inst, Send, Osc, Place, Tone, Env, Pitch]);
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
        assert_eq!(
            banks(&model),
            [Inst, Send, Osc, Place, Tone, Tone2, Env, Pitch]
        );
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
            &[],
        );
        assert_eq!(Bank::Mod.fields(&hz), [Field::ModAmount, Field::ModRate]);
        let synced = view(
            "return { model = synth.VA, mods = { { lfo = synth.LFO_SINE, sync = synth.SYNC_1_4 } } }",
            &[],
        );
        assert_eq!(Bank::Mod.fields(&synced), [Field::ModAmount]);
    }

    #[test]
    fn the_banks_follow_the_selected_part_and_modulator() {
        use Bank::*;
        let two = "return { parts = { { model = synth.SWARM }, \
                   { model = synth.VA, mods = { { shape = synth.AHD }, { lfo = synth.LFO_SINE } } } } }";
        assert_eq!(
            banks(&view(two, &[])),
            [Inst, Send, Osc, Place, Tone, Env, Pitch]
        );

        let second = view(two, &[Command::SelectPart(1), Command::SelectMod(1)]);
        assert_eq!(second.modulator, Some(ModView::Lfo { synced: false }));
        assert_eq!(banks(&second), [Inst, Send, Osc, Place, Tone, Mod]);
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
    fn rolling_a_flat_part_on_its_envelope_shows_its_level_envelope() {
        let v = view("return { model = synth.VA }", &[Command::Randomize(3)]);
        for bank in [Bank::Env, Bank::Env2, Bank::Pitch] {
            let mut sel = Selection::new();
            sel.show(bank);
            assert_eq!(sel.bank(&v), Bank::Mod, "{bank:?}");
        }
    }

    #[test]
    fn a_sample_part_turns_its_sample_controls_where_a_model_turns_its_own() {
        use Bank::*;
        let v = view(
            "return { model = synth.VA, filter = synth.LOWPASS }",
            &[Command::SetSample("kick".into())],
        );
        assert_eq!(
            banks(&v),
            [Inst, Send, Sample, Place, Tone, Env, Env2, Pitch]
        );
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
        assert_eq!(on_sample.bank(&flat(ModShape::Ahd)), Osc);
        let back = view(
            "return { sample = \"kick\" }",
            &[Command::SetModel(crate::plaits::Model::Va)],
        );
        assert!(banks(&back).contains(&Osc));
        assert!(!banks(&back).contains(&Sample));
        assert_eq!(Tone.fields(&back), [Field::Amp, Field::Aux, Field::Degrade]);
    }

    #[test]
    fn pitch_turns_slide_slide_time_freq_and_volume_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Pitch.fields(&flat(shape)),
                [Field::Slide, Field::SlideMs, Field::Freq, Field::Volume],
                "{shape:?}"
            );
        }
    }
}

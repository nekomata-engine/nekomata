//! The instrument editor's encoder banks: which four fields the encoders
//! turn. A bank's fields depend on the selected part ([`View`]): a model
//! part has model controls and tone where a waveform part has `param`, a
//! flat envelope has ENV and PITCH banks where a `mods` list has MOD
//! banks for the selected modulator. No raylib, so the mapping is tested
//! here and the Patches tab only draws it.

use super::patch_doc::{Document, Field};
use crate::modulator::{LfoRate, ModKind, ModShape};

/// A set of fields the four encoders control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bank {
    /// The instrument's pitch, volume and step-slide time.
    Inst,
    /// The part's source: `param`, or a model's controls.
    Osc,
    /// The part's placement: transpose, detune, delay, pin.
    Place,
    /// A model part's filter, amp and aux.
    Tone,
    /// A model part's low-pass gate.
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
    /// Whether the part plays a model (else a waveform).
    pub model: bool,
    pub filter: bool,
    pub gate: bool,
    pub pinned: bool,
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
    /// A waveform part with a flat envelope of `shape`: what a patch was.
    #[cfg(test)]
    pub(crate) fn flat(shape: ModShape) -> Self {
        View {
            model: false,
            filter: false,
            gate: false,
            pinned: false,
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
            model: part.model.is_some(),
            filter: part.filter.is_some(),
            gate: part.low_pass_gate,
            pinned: part.pin.is_some(),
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
            Bank::Inst => &[Freq, Volume, StepSlideMs],
            Bank::Osc if view.model => &[Harmonics, Timbre, Morph],
            Bank::Osc if view.flat.is_some() => &[Param, Freq, Volume, Slide],
            Bank::Osc => &[Param, Freq, Volume],
            Bank::Place if view.pinned => &[Transpose, Detune, Delay, Pin],
            Bank::Place => &[Transpose, Detune, Delay],
            Bank::Tone if view.filter => &[Cutoff, Resonance, Amp, Aux],
            Bank::Tone => &[Amp, Aux],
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
            Bank::Osc | Bank::Tone | Bank::Gate => Element::Wave,
            Bank::Env | Bank::Env2 | Bank::Mod | Bank::Mod2 => Element::Envelope,
            Bank::Inst | Bank::Place | Bank::Pitch => Element::PitchCurve,
        }
    }

    /// The bank button's label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Bank::Inst => "INST",
            Bank::Osc => "OSC",
            Bank::Place => "PLACE",
            Bank::Tone => "TONE",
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
    Wave,
    Envelope,
    PitchCurve,
}

/// The banks a part showing `view` has, in Tab order.
pub(crate) fn banks(view: &View) -> Vec<Bank> {
    use Bank::*;
    let mut list = vec![Inst, Osc, Place];
    if view.model {
        list.push(Tone);
        if view.gate {
            list.push(Gate);
        }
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
    /// shows as its nearest kin (ENV 2 as ENV, MOD 2 as MOD), else OSC.
    pub(crate) fn bank(&self, view: &View) -> Bank {
        let list = banks(view);
        let kin = match self.bank {
            Bank::Env2 | Bank::Pitch => Bank::Env,
            Bank::Mod2 => Bank::Mod,
            other => other,
        };
        [self.bank, kin]
            .into_iter()
            .find(|b| list.contains(b))
            .unwrap_or(Bank::Osc)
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
    use crate::tools::patch_doc::{self, Command, apply};

    const SHAPES: [ModShape; 3] = [ModShape::Ahd, ModShape::Adsr, ModShape::Drum];

    fn flat(shape: ModShape) -> View {
        View::flat(shape)
    }

    #[test]
    fn osc_turns_param_freq_volume_and_slide_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Osc.fields(&flat(shape)),
                [Field::Param, Field::Freq, Field::Volume, Field::Slide],
                "{shape:?}"
            );
        }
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
    fn a_waveform_part_has_the_patch_banks_after_inst_and_place() {
        use Bank::*;
        assert_eq!(
            banks(&flat(ModShape::Adsr)),
            [Inst, Osc, Place, Env, Env2, Pitch]
        );
        assert_eq!(banks(&flat(ModShape::Ahd)), [Inst, Osc, Place, Env, Pitch]);
        assert_eq!(banks(&flat(ModShape::Drum)), [Inst, Osc, Place, Env, Pitch]);
    }

    #[test]
    fn tab_cycles_the_part_s_banks_and_wraps() {
        let adsr = flat(ModShape::Adsr);
        let mut sel = Selection::new();
        let mut seen = vec![sel.bank(&adsr)];
        for _ in 0..6 {
            sel.next_bank(&adsr);
            seen.push(sel.bank(&adsr));
        }
        use Bank::*;
        assert_eq!(seen, [Osc, Place, Env, Env2, Pitch, Inst, Osc]);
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
        assert_eq!(sel.field(&ahd), Some(Field::Param));
        sel.select(2, &ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Volume));
        sel.next_bank(&ahd);
        assert_eq!(sel.field(&ahd), Some(Field::Delay));
    }

    #[test]
    fn env_2_has_no_third_or_fourth_encoder() {
        let adsr = flat(ModShape::Adsr);
        let mut sel = Selection::new();
        sel.select(3, &adsr);
        sel.show(Bank::Env2);
        assert_eq!(sel.field(&adsr), Some(Field::Volume));
        sel.select(0, &adsr);
        sel.select(2, &adsr);
        assert_eq!(sel.field(&adsr), Some(Field::Hold));
    }

    #[test]
    fn the_outline_follows_the_bank() {
        assert_eq!(Bank::Osc.element(), Element::Wave);
        assert_eq!(Bank::Tone.element(), Element::Wave);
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
        let mut doc = patch_doc::Document::new(patch_doc::load(text).unwrap());
        for &c in commands {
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
        assert_eq!(banks(&v), [Inst, Osc, Place, Tone, Gate, Mod, Mod2]);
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
        assert_eq!(
            Inst.fields(&v),
            [Field::Freq, Field::Volume, Field::StepSlideMs]
        );
    }

    #[test]
    fn the_bare_model_part_has_no_filter_gate_or_pin_encoders() {
        use Bank::*;
        let v = view("return { model = synth.VA }", &[]);
        assert_eq!(banks(&v), [Inst, Osc, Place, Tone, Env, Pitch]);
        assert_eq!(Tone.fields(&v), [Field::Amp, Field::Aux]);
        assert_eq!(
            Place.fields(&v),
            [Field::Transpose, Field::Detune, Field::Delay]
        );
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
        let two = "return { parts = { { wave = synth.SAW }, \
                   { model = synth.VA, mods = { { shape = synth.AHD }, { lfo = synth.LFO_SINE } } } } }";
        assert_eq!(banks(&view(two, &[])), [Inst, Osc, Place, Env, Pitch]);
        let second = view(two, &[Command::SelectPart(1), Command::SelectMod(1)]);
        assert_eq!(second.modulator, Some(ModView::Lfo { synced: false }));
        assert_eq!(banks(&second), [Inst, Osc, Place, Tone, Mod]);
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

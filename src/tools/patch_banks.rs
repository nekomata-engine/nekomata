//! The Patch editor's encoder banks: which four patch fields the encoders
//! turn. No raylib, so the mapping is tested here and the Patches tab only
//! draws it.

use super::patch_doc::Field;
use crate::modulator::ModShape;

/// A set of fields the four encoders control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bank {
    Osc,
    Env,
    Env2,
    Pitch,
}

impl Bank {
    /// The fields the encoders turn, left to right.
    /// Repeated fields (`volume`, `freq`) fill spare slots; every copy
    /// edits the same value. ENV 2 has two.
    pub(crate) fn fields(self, shape: ModShape) -> &'static [Field] {
        use Field::*;
        match (self, shape) {
            (Bank::Osc, _) => &[Param, Freq, Volume, Slide],
            (Bank::Env, ModShape::Adsr) => &[Attack, Decay, Sustain, Release],
            (Bank::Env, _) => &[Attack, Hold, Decay, Volume],
            (Bank::Env2, _) => &[Hold, Volume],
            (Bank::Pitch, _) => &[Slide, SlideMs, Freq, Volume],
        }
    }

    /// The screen drawing this bank drives, outlined while it shows.
    pub(crate) fn element(self) -> Element {
        match self {
            Bank::Osc => Element::Wave,
            Bank::Env | Bank::Env2 => Element::Envelope,
            Bank::Pitch => Element::PitchCurve,
        }
    }

    /// The bank button's label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Bank::Osc => "OSC",
            Bank::Env => "ENV",
            Bank::Env2 => "ENV 2",
            Bank::Pitch => "PITCH",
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

/// The banks a patch with `shape` shows, in Tab order.
pub(crate) fn banks(shape: ModShape) -> &'static [Bank] {
    use Bank::*;
    match shape {
        ModShape::Adsr => &[Osc, Env, Env2, Pitch],
        _ => &[Osc, Env, Pitch],
    }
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

    /// The bank showing for a patch with `shape`: ENV 2 shows as ENV once
    /// the shape isn't ADSR.
    pub(crate) fn bank(&self, shape: ModShape) -> Bank {
        if banks(shape).contains(&self.bank) {
            self.bank
        } else {
            Bank::Env
        }
    }

    /// Tab: the shape's next bank, wrapping.
    pub(crate) fn next_bank(&mut self, shape: ModShape) {
        let list = banks(shape);
        let current = self.bank(shape);
        let i = list.iter().position(|b| *b == current).unwrap_or(0);
        self.bank = list[(i + 1) % list.len()];
    }

    /// A bank button: shows `bank`, keeping the selected encoder.
    pub(crate) fn show(&mut self, bank: Bank) {
        self.bank = bank;
    }

    /// F1–F4: selects encoder `slot` (0-based) of the showing bank; a slot
    /// the bank has no field in is ignored.
    pub(crate) fn select(&mut self, slot: usize, shape: ModShape) {
        if slot < self.bank(shape).fields(shape).len() {
            self.slot = slot;
        }
    }

    /// The selected encoder's slot, kept within the showing bank.
    pub(crate) fn slot(&self, shape: ModShape) -> usize {
        let len = self.bank(shape).fields(shape).len();
        self.slot.min(len.saturating_sub(1))
    }

    /// The field the selected encoder turns.
    pub(crate) fn field(&self, shape: ModShape) -> Option<Field> {
        self.bank(shape)
            .fields(shape)
            .get(self.slot(shape))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPES: [ModShape; 3] = [ModShape::Ahd, ModShape::Adsr, ModShape::Drum];

    #[test]
    fn osc_turns_param_freq_volume_and_slide_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Osc.fields(shape),
                [Field::Param, Field::Freq, Field::Volume, Field::Slide],
                "{shape:?}"
            );
        }
    }

    #[test]
    fn env_turns_attack_hold_decay_volume_for_ahd_and_drum() {
        for shape in [ModShape::Ahd, ModShape::Drum] {
            assert_eq!(
                Bank::Env.fields(shape),
                [Field::Attack, Field::Hold, Field::Decay, Field::Volume],
                "{shape:?}"
            );
        }
    }

    #[test]
    fn env_turns_attack_decay_sustain_release_for_adsr() {
        assert_eq!(
            Bank::Env.fields(ModShape::Adsr),
            [Field::Attack, Field::Decay, Field::Sustain, Field::Release]
        );
    }

    #[test]
    fn env_2_turns_hold_and_volume() {
        assert_eq!(
            Bank::Env2.fields(ModShape::Adsr),
            [Field::Hold, Field::Volume]
        );
    }

    #[test]
    fn env_2_appears_only_for_adsr() {
        use Bank::*;
        assert_eq!(banks(ModShape::Adsr), [Osc, Env, Env2, Pitch]);
        assert_eq!(banks(ModShape::Ahd), [Osc, Env, Pitch]);
        assert_eq!(banks(ModShape::Drum), [Osc, Env, Pitch]);
    }

    #[test]
    fn tab_cycles_the_shapes_banks_and_wraps() {
        let mut sel = Selection::new();
        let mut seen = vec![sel.bank(ModShape::Adsr)];
        for _ in 0..4 {
            sel.next_bank(ModShape::Adsr);
            seen.push(sel.bank(ModShape::Adsr));
        }
        use Bank::*;
        assert_eq!(seen, [Osc, Env, Env2, Pitch, Osc]);

        let mut sel = Selection::new();
        sel.next_bank(ModShape::Ahd);
        sel.next_bank(ModShape::Ahd);
        assert_eq!(sel.bank(ModShape::Ahd), Pitch);
    }

    #[test]
    fn leaving_adsr_on_env_2_shows_env_and_tab_goes_on_to_pitch() {
        let mut sel = Selection::new();
        sel.next_bank(ModShape::Adsr);
        sel.next_bank(ModShape::Adsr);
        assert_eq!(sel.bank(ModShape::Ahd), Bank::Env);
        sel.next_bank(ModShape::Ahd);
        assert_eq!(sel.bank(ModShape::Ahd), Bank::Pitch);
    }

    #[test]
    fn f_keys_select_an_encoder_that_stays_selected_across_banks() {
        let mut sel = Selection::new();
        assert_eq!(sel.field(ModShape::Ahd), Some(Field::Param));
        sel.select(2, ModShape::Ahd);
        assert_eq!(sel.field(ModShape::Ahd), Some(Field::Volume));
        sel.next_bank(ModShape::Ahd);
        assert_eq!(sel.field(ModShape::Ahd), Some(Field::Decay));
    }

    #[test]
    fn env_2_has_no_third_or_fourth_encoder() {
        let mut sel = Selection::new();
        sel.select(3, ModShape::Adsr);
        sel.next_bank(ModShape::Adsr);
        sel.next_bank(ModShape::Adsr);
        assert_eq!(sel.bank(ModShape::Adsr), Bank::Env2);
        assert_eq!(sel.field(ModShape::Adsr), Some(Field::Volume));
        sel.select(0, ModShape::Adsr);
        sel.select(2, ModShape::Adsr);
        assert_eq!(sel.field(ModShape::Adsr), Some(Field::Hold));
    }

    #[test]
    fn the_outline_follows_the_bank() {
        assert_eq!(Bank::Osc.element(), Element::Wave);
        assert_eq!(Bank::Env.element(), Element::Envelope);
        assert_eq!(Bank::Env2.element(), Element::Envelope);
        assert_eq!(Bank::Pitch.element(), Element::PitchCurve);
    }

    #[test]
    fn a_bank_button_shows_its_bank_and_keeps_the_encoder() {
        let mut sel = Selection::new();
        sel.select(1, ModShape::Ahd);
        sel.show(Bank::Pitch);
        assert_eq!(sel.bank(ModShape::Ahd), Bank::Pitch);
        assert_eq!(sel.field(ModShape::Ahd), Some(Field::SlideMs));
    }

    #[test]
    fn pitch_turns_slide_slide_time_freq_and_volume_for_every_shape() {
        for shape in SHAPES {
            assert_eq!(
                Bank::Pitch.fields(shape),
                [Field::Slide, Field::SlideMs, Field::Freq, Field::Volume],
                "{shape:?}"
            );
        }
    }
}

//! Category presets, the instrument editor's starting points, and the
//! automatic name a new instrument takes from its preset (`jump_1`). No
//! raylib. Each is one part, a model set the way `nekomata migrate` maps
//! the waveform the preset used to play (see `super::migrate`).

use super::instrument_doc::{Field, InstrumentDoc};
use crate::modulator::ModShape;
use crate::plaits::Model;

/// A category preset in the preset picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preset {
    Coin,
    Jump,
    Laser,
    Hit,
    Blip,
    Drum,
    Bass,
    Lead,
    Pad,
}

impl Preset {
    /// Every preset, in picker order.
    pub(crate) const ALL: [Preset; 9] = [
        Preset::Coin,
        Preset::Jump,
        Preset::Laser,
        Preset::Hit,
        Preset::Blip,
        Preset::Drum,
        Preset::Bass,
        Preset::Lead,
        Preset::Pad,
    ];

    /// The preset's name: its picker label and a new patch's name stem.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Preset::Coin => "coin",
            Preset::Jump => "jump",
            Preset::Laser => "laser",
            Preset::Hit => "hit",
            Preset::Blip => "blip",
            Preset::Drum => "drum",
            Preset::Bass => "bass",
            Preset::Lead => "lead",
            Preset::Pad => "pad",
        }
    }

    /// The preset's instrument. Fields it doesn't name hold the engine's
    /// defaults, as in a file that leaves them out.
    pub(crate) fn patch(self) -> InstrumentDoc {
        use Field::*;
        use ModShape::{Adsr, Ahd, Drum};
        use Model::{Fm2, Particle, Va};
        let (model, shape, fields): (Model, ModShape, &[(Field, f32)]) = match self {
            // A quick upward fourth.
            Preset::Coin => (
                Va,
                Ahd,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.5),
                    (Morph, 1.0),
                    (Freq, 987.77),
                    (Volume, 1.0),
                    (Attack, 0.0),
                    (Hold, 60.0),
                    (Decay, 220.0),
                    (Slide, 5.0),
                    (SlideMs, 40.0),
                ],
            ),
            // An octave rise.
            Preset::Jump => (
                Va,
                Ahd,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.308),
                    (Morph, 1.0),
                    (Freq, 261.63),
                    (Volume, 1.0),
                    (Attack, 2.0),
                    (Hold, 0.0),
                    (Decay, 250.0),
                    (Slide, 12.0),
                    (SlideMs, 200.0),
                ],
            ),
            // A two-octave fall.
            Preset::Laser => (
                Va,
                Ahd,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.0),
                    (Morph, 0.48),
                    (Freq, 1760.0),
                    (Volume, 1.0),
                    (Attack, 0.0),
                    (Hold, 0.0),
                    (Decay, 200.0),
                    (Slide, -24.0),
                    (SlideMs, 200.0),
                ],
            ),
            // Noise, pinned: it never followed the note.
            Preset::Hit => (
                Particle,
                Drum,
                &[
                    (Harmonics, 0.0),
                    (Timbre, 1.0),
                    (Morph, 0.5),
                    (Freq, 220.0),
                    (Volume, 1.0),
                    (Pin, 12142.0),
                    (Attack, 0.0),
                    (Hold, 0.0),
                    (Decay, 150.0),
                ],
            ),
            Preset::Blip => (
                Va,
                Ahd,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.5),
                    (Morph, 1.0),
                    (Freq, 1046.5),
                    (Volume, 1.0),
                    (Attack, 0.0),
                    (Hold, 20.0),
                    (Decay, 40.0),
                ],
            ),
            // A kick: a sine falling fast.
            Preset::Drum => (
                Fm2,
                Drum,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.0),
                    (Morph, 0.5),
                    (Freq, 110.0),
                    (Volume, 1.0),
                    (Attack, 0.0),
                    (Hold, 0.0),
                    (Decay, 300.0),
                    (Slide, -24.0),
                    (SlideMs, 120.0),
                ],
            ),
            Preset::Bass => (
                Va,
                Adsr,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.0),
                    (Morph, 0.48),
                    (Freq, 65.41),
                    (Volume, 1.0),
                    (Attack, 5.0),
                    (Decay, 200.0),
                    (Sustain, 0.6),
                    (Release, 120.0),
                ],
            ),
            Preset::Lead => (
                Va,
                Adsr,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.346),
                    (Morph, 1.0),
                    (Freq, 523.25),
                    (Volume, 1.0),
                    (Attack, 10.0),
                    (Decay, 150.0),
                    (Sustain, 0.7),
                    (Release, 200.0),
                ],
            ),
            Preset::Pad => (
                Va,
                Adsr,
                &[
                    (Harmonics, 0.5),
                    (Timbre, 0.0),
                    (Morph, 0.0),
                    (Aux, 1.0),
                    (Freq, 261.63),
                    (Volume, 0.88),
                    (Attack, 400.0),
                    (Decay, 600.0),
                    (Sustain, 0.8),
                    (Release, 800.0),
                ],
            ),
        };
        InstrumentDoc::from_fields(model, shape, fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::instrument_doc;

    #[test]
    fn the_picker_lists_the_nine_categories() {
        let names: Vec<&str> = Preset::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(
            names,
            [
                "coin", "jump", "laser", "hit", "blip", "drum", "bass", "lead", "pad"
            ]
        );
    }

    #[test]
    fn every_preset_saves_and_loads_back_unchanged() {
        for preset in Preset::ALL {
            let patch = preset.patch();
            assert_eq!(
                instrument_doc::load(&instrument_doc::save(&patch)),
                Ok(patch),
                "{preset:?}"
            );
        }
    }

    #[test]
    fn presets_are_distinct_sounds() {
        for (i, a) in Preset::ALL.iter().enumerate() {
            for b in &Preset::ALL[i + 1..] {
                assert_ne!(a.patch(), b.patch(), "{a:?} {b:?}");
            }
        }
    }
}

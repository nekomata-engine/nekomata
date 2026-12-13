//! Category presets, the Patch editor's starting points, and the
//! automatic name a new patch takes from its preset (`jump_1`). No raylib.

use super::patch_doc::{Field, PatchDoc};
use crate::modulator::ModShape;
use crate::synth::Waveform;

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

    /// The preset's patch. Fields it doesn't name hold the engine's
    /// defaults, as in a file that leaves them out.
    pub(crate) fn patch(self) -> PatchDoc {
        use Field::*;
        use ModShape::{Adsr, Ahd, Drum};
        use Waveform::{Noise, Saw, Sine, Square, Triangle};
        let (wave, shape, fields): (Waveform, ModShape, &[(Field, f32)]) = match self {
            // A quick upward fourth.
            Preset::Coin => (
                Square,
                Ahd,
                &[
                    (Param, 0.5),
                    (Freq, 987.77),
                    (Volume, 0.6),
                    (Attack, 0.0),
                    (Hold, 60.0),
                    (Decay, 220.0),
                    (Slide, 5.0),
                    (SlideMs, 40.0),
                ],
            ),
            // An octave rise.
            Preset::Jump => (
                Square,
                Ahd,
                &[
                    (Param, 0.25),
                    (Freq, 261.63),
                    (Volume, 0.6),
                    (Attack, 2.0),
                    (Hold, 0.0),
                    (Decay, 250.0),
                    (Slide, 12.0),
                    (SlideMs, 200.0),
                ],
            ),
            // A two-octave fall.
            Preset::Laser => (
                Saw,
                Ahd,
                &[
                    (Param, 0.0),
                    (Freq, 1760.0),
                    (Volume, 0.5),
                    (Attack, 0.0),
                    (Hold, 0.0),
                    (Decay, 200.0),
                    (Slide, -24.0),
                    (SlideMs, 200.0),
                ],
            ),
            Preset::Hit => (
                Noise,
                Drum,
                &[
                    (Param, 0.3),
                    (Freq, 220.0),
                    (Volume, 0.8),
                    (Attack, 0.0),
                    (Hold, 0.0),
                    (Decay, 150.0),
                    (Slide, -12.0),
                    (SlideMs, 100.0),
                ],
            ),
            Preset::Blip => (
                Square,
                Ahd,
                &[
                    (Param, 0.5),
                    (Freq, 1046.5),
                    (Volume, 0.5),
                    (Attack, 0.0),
                    (Hold, 20.0),
                    (Decay, 40.0),
                ],
            ),
            // A kick: a sine falling fast.
            Preset::Drum => (
                Sine,
                Drum,
                &[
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
                Saw,
                Adsr,
                &[
                    (Param, 0.5),
                    (Freq, 65.41),
                    (Volume, 0.8),
                    (Attack, 5.0),
                    (Decay, 200.0),
                    (Sustain, 0.6),
                    (Release, 120.0),
                ],
            ),
            Preset::Lead => (
                Square,
                Adsr,
                &[
                    (Param, 0.3),
                    (Freq, 523.25),
                    (Volume, 0.6),
                    (Attack, 10.0),
                    (Decay, 150.0),
                    (Sustain, 0.7),
                    (Release, 200.0),
                ],
            ),
            Preset::Pad => (
                Triangle,
                Adsr,
                &[
                    (Param, 0.5),
                    (Freq, 261.63),
                    (Volume, 0.5),
                    (Attack, 400.0),
                    (Decay, 600.0),
                    (Sustain, 0.8),
                    (Release, 800.0),
                ],
            ),
        };
        PatchDoc::from_fields(wave, shape, fields)
    }
}

/// The name for a new patch made from the preset named `stem`: `stem_1`,
/// or the lowest-numbered `stem_<n>` no name in `existing` takes. Names
/// are compared ignoring case, as some file systems do.
pub(crate) fn new_patch_name(stem: &str, existing: &[String]) -> String {
    (1..)
        .map(|n| format!("{stem}_{n}"))
        .find(|name| !existing.iter().any(|e| e.eq_ignore_ascii_case(name)))
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::patch_doc;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_new_patch_is_named_after_its_preset() {
        assert_eq!(new_patch_name("jump", &[]), "jump_1");
        assert_eq!(
            new_patch_name("jump", &names(&["coin_1", "jump"])),
            "jump_1"
        );
    }

    #[test]
    fn a_new_patch_name_never_clashes() {
        assert_eq!(
            new_patch_name("jump", &names(&["jump_1", "jump_2"])),
            "jump_3"
        );
        assert_eq!(
            new_patch_name("jump", &names(&["jump_1", "jump_3"])),
            "jump_2"
        );
        assert_eq!(new_patch_name("jump", &names(&["JUMP_1"])), "jump_2");
    }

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
                patch_doc::load(&patch_doc::save(&patch)),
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

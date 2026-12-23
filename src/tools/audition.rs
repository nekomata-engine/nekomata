//! The tools window playing synth voices through the same callback mixer a
//! game uses. Shared by the instrument and song editors.
//!
//! Auditioning ignores the game's saved volume settings: the tools process
//! never reads them, and [`attach_mixer`] sets both synth buses to full.

use super::instrument_doc::InstrumentDoc;
use crate::audio_engine::{Bus, Event, InstrumentOpts, PartOpts, engine};
use crate::sample::SampleName;
use sola_raylib::prelude::RaylibAudio;

/// The owner tag on every voice the tools window starts, so they can be
/// stopped together. Song ids count up from `2^32` and never reach it.
pub(crate) const AUDITION_OWNER: u64 = u64::MAX;

/// Attaches the callback mixer to the tools window's audio device. The
/// device is `'static` because the mixer must never outlive it.
pub(super) fn attach_mixer(audio: &'static RaylibAudio) {
    engine().set_sfx_volume(1.0);
    engine().set_music_volume(1.0);
    // SAFETY: `audio` is 'static, so it outlives the attachment.
    unsafe { crate::audio_engine::attach(audio) };
    // After the mixer, so the patch screen's trace sees its voices.
    super::scope::attach(audio);
}

/// Starts `doc` at its own pitch and returns the voice id. AHD and DRUM
/// voices end by themselves; an ADSR voice sustains until [`note_off`].
pub(super) fn note_on(doc: &InstrumentDoc) -> u32 {
    let id = engine().next_id();
    let mut patch = doc.to_opts().resolve(id, Bus::Sfx);
    patch.owner = AUDITION_OWNER;
    engine().post(Event::NoteOn(patch));
    id
}

/// Plays the sample `stem` (the file `sfx/<stem>.wav`) once at its
/// recorded speed, as one sample part at C4, and returns the voice id.
/// The mixer finds the file among the samples the tools window loaded;
/// one it doesn't hold plays nothing. Errors only when no more sample
/// names fit in the run.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the samples picker calls it from #454 on")
)]
pub(super) fn play_sample(stem: &str) -> Result<u32, String> {
    let part = PartOpts {
        sample: Some(SampleName::intern(stem)?),
        ..PartOpts::default()
    };
    let opts = InstrumentOpts {
        freq_hz: Some(C4_HZ),
        parts: [Some(part), None],
        ..InstrumentOpts::default()
    };
    let id = engine().next_id();
    let mut patch = opts.resolve(id, Bus::Sfx);
    patch.owner = AUDITION_OWNER;
    engine().post(Event::NoteOn(patch));
    Ok(id)
}

/// C4, the note that plays a sample at its recorded speed.
const C4_HZ: f32 = 261.625_58;

/// Releases the voice `note_on` returned.
pub(super) fn note_off(id: u32) {
    engine().post(Event::NoteOff { id });
}

/// Stops voice `id` at once, whatever its release, with a fade too short
/// to hear as one. A voice that has ended is left alone.
pub(super) fn cut(id: u32) {
    engine().post(Event::Kill { id });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Event, engine, lock_engine_for_test};
    use crate::tools::instrument_doc;

    #[test]
    fn auditioning_a_patch_produces_a_sounding_voice() {
        let _guard = lock_engine_for_test();
        engine().post(Event::StopOwner {
            owner: AUDITION_OWNER,
        });
        let _ = engine().active_owners();

        // ADSR so the voice is still sounding when the test looks.
        let doc = instrument_doc::load("return { shape = synth.ADSR, sustain = 0.8 }").unwrap();
        note_on(&doc);

        let owners = engine().active_owners();
        assert!(
            owners.contains(&AUDITION_OWNER),
            "audition must start a voice in the callback mixer (owners {owners:?})"
        );
        engine().post(Event::StopOwner {
            owner: AUDITION_OWNER,
        });
    }

    /// A file under `sfx/` plays by itself as `synth.sfx` would play the
    /// instrument `nekomata migrate` writes for it: one sample part at C4,
    /// its recorded speed, in the callback mixer.
    #[test]
    fn a_sample_plays_through_the_mixer_until_it_runs_out() {
        let _guard = lock_engine_for_test();
        engine().post(Event::StopOwner {
            owner: AUDITION_OWNER,
        });
        let _ = engine().active_owners();

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sfx")).unwrap();
        // Half a second at 48 kHz: still sounding after a few buffers.
        std::fs::write(
            dir.path().join("sfx/hum.wav"),
            crate::sample::test_support::wav16(48_000, 1, &[8000; 24_000]),
        )
        .unwrap();
        let _samples = super::super::samples::ProjectSamples::load(dir.path(), engine());

        let id = play_sample("hum").unwrap();
        let _ = engine().active_owners();
        assert!(engine().is_sounding(id), "the sample is playing");
        for _ in 0..1_000 {
            let _ = engine().active_owners();
        }
        assert!(
            !engine().is_sounding(id),
            "a forward sample ends with its file"
        );
    }

    #[test]
    fn a_two_part_adsr_instrument_holds_at_a_piano_note_until_released() {
        let _guard = lock_engine_for_test();
        engine().post(Event::StopOwner {
            owner: AUDITION_OWNER,
        });
        let _ = engine().active_owners();

        let doc = instrument_doc::load(
            "return { parts = { \
             { model = synth.VA, mods = { { shape = synth.ADSR, sustain = 0.8 } } }, \
             { model = synth.WAVESHAPING, transpose = 12, shape = synth.ADSR, sustain = 0.8 } } }",
        )
        .unwrap();
        assert!(doc.sustains(), "every part's level holds while gated");
        // A piano key: the instrument at another pitch, `freq` unchanged.
        let id = note_on(&InstrumentDoc {
            freq: 261.63,
            ..doc.clone()
        });
        for _ in 0..20 {
            let _ = engine().active_owners();
        }
        assert!(engine().active_owners().contains(&AUDITION_OWNER));
        note_off(id);
        engine().post(Event::StopOwner {
            owner: AUDITION_OWNER,
        });
    }
}

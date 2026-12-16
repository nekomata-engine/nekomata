//! The tools window playing synth voices through the same callback mixer a
//! game uses. Shared by the patch and pattern editors.
//!
//! Auditioning ignores the game's saved volume settings: the tools process
//! never reads them, and [`attach_mixer`] sets both synth buses to full.

use super::instrument_doc::InstrumentDoc;
use crate::audio_engine::{Bus, Event, engine};
use sola_raylib::prelude::RaylibAudio;

/// The owner tag on every voice the tools window starts, so they can be
/// stopped together. Pattern ids count up from 1 and never reach it.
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

/// Releases the voice `note_on` returned.
pub(super) fn note_off(id: u32) {
    engine().post(Event::NoteOff { id });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{ENGINE_TEST_LOCK, Event, engine};
    use crate::tools::instrument_doc;

    #[test]
    fn auditioning_a_patch_produces_a_sounding_voice() {
        let _guard = ENGINE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

    #[test]
    fn a_two_part_adsr_instrument_holds_at_a_piano_note_until_released() {
        let _guard = ENGINE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

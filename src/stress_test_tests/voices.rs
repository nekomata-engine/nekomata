use mlua::prelude::*;

use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};
use crate::audio_engine::{Bus, InstrumentOpts, MAX_VOICES, PartOpts, engine};
use crate::plaits::Model;
use crate::synth::SAMPLE_RATE;

/// How many voices are held, once the mixer knows of every change.
fn held() -> usize {
    engine().render_for_test(1);
    engine().held_voices().len()
}

#[test]
fn the_voices_scene_reaches_its_cap_at_the_voice_limit() {
    let results = StressTest::start(&["Voices"]).finish(|_| ON_TIME);
    assert_eq!(
        results[1],
        format!("Voices: {MAX_VOICES} voices, 16.67 ms, reached its cap")
    );
}

#[test]
fn the_voices_scene_finds_a_limit_below_its_cap() {
    let results = StressTest::start(&["Voices"]).finish(on_time_up_to(20));
    assert_just_below(limit_of("Voices", "voices", &results), 20);
}

/// The load goes up to 28, back to 19 and up again on this machine, then
/// the scene ends.
#[test]
fn the_voices_scene_holds_a_voice_per_unit_and_silences_them_when_it_ends() {
    let mut test = StressTest::start(&["Voices"]);
    let mut most = 0;
    test.run_to_end(on_time_up_to(20), |test| {
        let load = test.load();
        assert_eq!(held() as i64, load);
        most = most.max(load);
    });
    assert_eq!(most, 28);
    engine().render_for_test(SAMPLE_RATE as usize);
    assert_eq!(engine().sounding_for_test(), 0);
}

/// The engine drops voices on a device that can't mix them all. The frame
/// time says nothing about it, since the sound has a thread of its own.
#[test]
fn a_load_the_engine_drops_voices_of_is_past_the_limit() {
    let mut test = StressTest::start(&["Voices"]);
    test.run_to_end(
        |_| ON_TIME,
        |_| {
            engine().render_for_test(1);
            engine().drop_voices_past(20);
            engine().render_for_test(SAMPLE_RATE as usize / 60);
        },
    );
    assert_just_below(limit_of("Voices", "voices", &test.results()), 20);
}

#[test]
fn the_voices_scene_keeps_its_voices_sounding_for_longer_than_a_step() {
    let mut test = StressTest::start(&["Voices"]);
    test.draw_scene(1);
    let load = test.load() as usize;
    engine().render_for_test(SAMPLE_RATE as usize * 7);
    assert_eq!(held(), load);
}

/// Any other sound would make the scene about that sound's cost.
#[test]
fn every_voice_plays_the_default_va_model_and_feeds_no_send() {
    let mut test = StressTest::start_after(
        "Played = {}
         local sfx = synth.sfx
         synth.sfx = function(opts)
           Played[#Played + 1] = opts
           return sfx(opts)
         end",
        &["Voices"],
    );
    test.finish(|_| ON_TIME);
    let played: Vec<LuaTable> = test.eval("Played");
    assert_eq!(played.len(), MAX_VOICES);
    let default = PartOpts::default().resolve();
    assert_eq!(default.model.model, Model::Va);
    for opts in &played {
        let instrument = InstrumentOpts::from_lua_table(opts)
            .unwrap()
            .resolve(0, Bus::Sfx);
        assert_eq!((instrument.reverb, instrument.delay_send), (0.0, 0.0));
        let [Some(part), None] = instrument.parts else {
            panic!("not one part: {:?}", instrument.parts);
        };
        assert_eq!(part.model, default.model);
        assert_eq!(part.tone, default.tone);
        assert!(part.sample.is_none());
    }
}

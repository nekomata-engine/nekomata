use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};
use crate::audio_engine::{Event, MAX_VOICES, engine};
use crate::synth::SAMPLE_RATE;

/// A run of the voices scene, on an engine that plays nothing else.
fn start() -> StressTest {
    let test = StressTest::start(&["Voices"]);
    engine().post(Event::StopAll);
    engine().render_for_test(SAMPLE_RATE as usize);
    assert_eq!(engine().sounding_for_test(), 0);
    test
}

/// How many voices are held, once the mixer knows of every change.
fn held() -> usize {
    engine().render_for_test(1);
    engine().held_voices().len()
}

#[test]
fn the_voices_scene_reaches_its_cap_at_the_voice_limit() {
    let results = start().finish(|_| ON_TIME);
    assert_eq!(
        results[1],
        format!("Voices: {MAX_VOICES} voices, 16.67 ms, reached its cap")
    );
}

#[test]
fn the_voices_scene_finds_a_limit_below_its_cap() {
    let results = start().finish(on_time_up_to(20));
    assert_just_below(limit_of("Voices", "voices", &results), 20);
}

/// The load goes up to 28, back to 19 and up again on this machine, then
/// the scene ends.
#[test]
fn the_voices_scene_holds_a_voice_per_unit_and_silences_them_when_it_ends() {
    let mut test = start();
    let mut machine = on_time_up_to(20);
    let mut most = 0;
    while !test.finished() {
        let load = test.load();
        test.update(machine(load));
        if !test.finished() {
            let load = test.load();
            assert_eq!(held() as i64, load);
            most = most.max(load);
        }
    }
    assert_eq!(most, 28);
    engine().render_for_test(SAMPLE_RATE as usize);
    assert_eq!(engine().sounding_for_test(), 0);
}

#[test]
fn the_voices_scene_keeps_its_voices_sounding_for_longer_than_a_step() {
    let mut test = start();
    test.draw_scene(1);
    let load = test.load() as usize;
    engine().render_for_test(SAMPLE_RATE as usize * 7);
    assert_eq!(held(), load);
}

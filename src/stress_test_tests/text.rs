use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};

/// The labels one `_draw` of the running scene draws, without the three
/// lines of the readout and the two buttons over them.
fn draw_labels(test: &mut StressTest) -> Vec<String> {
    let mut texts = test.draw();
    texts.truncate(texts.len() - 5);
    texts
}

#[test]
fn the_text_scene_finds_its_limit() {
    let results = StressTest::start(&["Text"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Text", "labels", &results), 1234);
}

#[test]
fn the_text_scene_draws_labels_of_16_characters() {
    let mut test = StressTest::start(&["Text"]);
    test.draw_scene(5);
    let load = test.load() as usize;
    let labels = draw_labels(&mut test);
    assert_eq!(labels.len(), load);
    for label in labels {
        assert_eq!(label.chars().count(), 16, "{label:?}");
    }
}

/// Over enough frames for each label's number to pass 9999 and start over.
#[test]
fn exactly_4_characters_of_a_label_change_every_frame() {
    let mut test = StressTest::start(&["Text"]);
    test.draw_scene(1);
    let mut before = draw_labels(&mut test);
    for _ in 0..30 {
        test.update(ON_TIME);
        let after = draw_labels(&mut test);
        for (old, new) in before.iter().zip(&after) {
            let changed = old.chars().zip(new.chars()).filter(|(a, b)| a != b).count();
            assert_eq!(changed, 4, "{old:?} became {new:?}");
        }
        before = after;
    }
}

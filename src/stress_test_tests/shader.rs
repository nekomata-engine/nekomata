use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};
use crate::shader::ShaderValue;

/// The part of a shader's file below its declarations, which differ
/// between the desktop and the GLSL ES file, in desktop GLSL.
fn program(source: &str) -> String {
    let (_, program) = source
        .split_once("// The same in both files from here on.\n")
        .expect("the line above the shared part");
    program
        .replace("texture2D(", "texture(")
        .replace("gl_FragColor", "finalColor")
}

/// Checks that the stress test's shader `name` is one program in its two
/// files, and gives it.
#[track_caller]
pub(super) fn same_program(name: &str) -> String {
    let read = |file: String| {
        let path = format!("examples/stress_test/shaders/{file}");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    let desktop = program(&read(format!("{name}.fs")));
    assert_eq!(desktop, program(&read(format!("{name}_es.fs"))));
    desktop
}

/// Runs the shader scene to its end, and checks that its shader was on
/// with the load for its rounds until then.
#[track_caller]
fn finish(mut machine: impl FnMut(i64) -> f32) -> Vec<String> {
    let mut test = StressTest::start(&["Shader"]);
    test.draw_scene(1);
    while !test.finished() {
        let load = test.load();
        test.draw();
        let shader = test.game.link().shader.clone();
        let shader = shader.borrow();
        assert_eq!(shader.requested_for_test(), Some(Some("rounds")));
        let Some(ShaderValue::Float(rounds)) = shader.uniform_for_test("u_rounds") else {
            panic!("the shader isn't told its rounds");
        };
        assert_eq!(rounds, load as f32);
        drop(shader);
        test.update(machine(load));
    }
    let shader = test.game.link().shader.clone();
    assert_eq!(shader.borrow().requested_for_test(), Some(None));
    test.draw()
}

#[test]
fn the_shader_scene_finds_its_limit_and_turns_its_shader_off() {
    let results = finish(on_time_up_to(1234));
    assert_just_below(limit_of("Shader", "rounds per pixel", &results), 1234);
}

#[test]
fn the_shader_scene_reaches_its_cap_at_the_most_rounds_its_shader_does() {
    let program = same_program("rounds");
    let (_, most) = program.split_once("const int MAX_ROUNDS = ").unwrap();
    let (most, _) = most.split_once(';').unwrap();
    let results = finish(|_| ON_TIME);
    assert_eq!(
        results[1],
        format!("Shader: {most} rounds per pixel, 16.67 ms, reached its cap")
    );
}

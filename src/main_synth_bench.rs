//! The `nekomata-synth-bench` binary: the synth benchmarks, headless, for
//! the web build and Android (the `synth-bench` feature).

fn main() -> std::process::ExitCode {
    nekomata::synth_bench()
}

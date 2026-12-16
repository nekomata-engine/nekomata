//! The six sine operators and the DX7's 32 algorithms: how each operator
//! is phase-modulated and where its output goes.
//!
//! Ported from `plaits/dsp/fm/{operator,algorithms}.{h,cc}`. Each algorithm
//! is "compiled", as Plaits does, into calls to a few specialised
//! renderers, at Rust compile time. Copyright 2021 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::units::sine_pm;

/// One operator's running state.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Operator {
    pub phase: u32,
    pub amplitude: f32,
}

/// Modulation sources a renderer reads.
const SOURCE_EXTERNAL: i32 = -2;
const SOURCE_NONE: i32 = -1;
const SOURCE_FEEDBACK: i32 = 0;

// Opcode bits: where an operator writes (a buffer), what it reads.
const DESTINATION_MASK: u8 = 0x03;
const SOURCE_MASK: u8 = 0x30;
const SOURCE_FEEDBACK_BITS: u8 = 0x30;
const ADDITIVE_FLAG: u8 = 0x04;
const FEEDBACK_SOURCE_FLAG: u8 = 0x40;

const fn modulated_by(n: u8) -> u8 {
    n << 4
}
const fn add(n: u8) -> u8 {
    n | ADDITIVE_FLAG
}
const fn out(n: u8) -> u8 {
    n
}
const FB_SRC: u8 = FEEDBACK_SOURCE_FLAG;
const FB_DST: u8 = modulated_by(3);
const FB: u8 = FB_SRC | FB_DST;
const NO_MOD: u8 = modulated_by(0);
const OUTPUT: u8 = add(0);
const M1: u8 = modulated_by(1);
const M2: u8 = modulated_by(2);

/// Each algorithm's opcodes, operator 6 first (from the DX7).
#[rustfmt::skip]
const OPCODES: [[u8; 6]; 32] = [
    [FB | out(1), M1 | out(1), M1 | out(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0)],
    [NO_MOD | out(1), M1 | out(1), M1 | out(1), M1 | OUTPUT, FB | out(1), M1 | add(0)],
    [FB | out(1), M1 | out(1), M1 | OUTPUT, NO_MOD | out(1), M1 | out(1), M1 | add(0)],
    [FB_DST | NO_MOD | out(1), M1 | out(1), FB_SRC | M1 | OUTPUT, NO_MOD | out(1), M1 | out(1), M1 | add(0)],
    [FB | out(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0), NO_MOD | out(1), M1 | add(0)],
    [FB_DST | NO_MOD | out(1), FB_SRC | M1 | OUTPUT, NO_MOD | out(1), M1 | add(0), NO_MOD | out(1), M1 | add(0)],
    [FB | out(1), M1 | out(1), NO_MOD | add(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0)],
    [NO_MOD | out(1), M1 | out(1), FB | add(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0)],
    [NO_MOD | out(1), M1 | out(1), NO_MOD | add(1), M1 | OUTPUT, FB | out(1), M1 | add(0)],
    [NO_MOD | out(1), NO_MOD | add(1), M1 | OUTPUT, FB | out(1), M1 | out(1), M1 | add(0)],
    [FB | out(1), NO_MOD | add(1), M1 | OUTPUT, NO_MOD | out(1), M1 | out(1), M1 | add(0)],
    [NO_MOD | out(1), NO_MOD | add(1), NO_MOD | add(1), M1 | OUTPUT, FB | out(1), M1 | add(0)],
    [FB | out(1), NO_MOD | add(1), NO_MOD | add(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0)],
    [FB | out(1), NO_MOD | add(1), M1 | out(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0)],
    [NO_MOD | out(1), NO_MOD | add(1), M1 | out(1), M1 | OUTPUT, FB | out(1), M1 | add(0)],
    [FB | out(1), M1 | out(1), NO_MOD | out(2), M2 | add(1), NO_MOD | add(1), M1 | OUTPUT],
    [NO_MOD | out(1), M1 | out(1), NO_MOD | out(2), M2 | add(1), FB | add(1), M1 | OUTPUT],
    [NO_MOD | out(1), M1 | out(1), M1 | out(1), FB | add(1), NO_MOD | add(1), M1 | OUTPUT],
    [FB | out(1), M1 | OUTPUT, M1 | add(0), NO_MOD | out(1), M1 | out(1), M1 | add(0)],
    [NO_MOD | out(1), NO_MOD | add(1), M1 | OUTPUT, FB | out(1), M1 | add(0), M1 | add(0)],
    [NO_MOD | out(1), M1 | OUTPUT, M1 | add(0), FB | out(1), M1 | add(0), M1 | add(0)],
    [FB | out(1), M1 | OUTPUT, M1 | add(0), M1 | add(0), NO_MOD | out(1), M1 | add(0)],
    [FB | out(1), M1 | OUTPUT, M1 | add(0), NO_MOD | out(1), M1 | add(0), NO_MOD | add(0)],
    [FB | out(1), M1 | OUTPUT, M1 | add(0), M1 | add(0), NO_MOD | add(0), NO_MOD | add(0)],
    [FB | out(1), M1 | OUTPUT, M1 | add(0), NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0)],
    [FB | out(1), NO_MOD | add(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0), NO_MOD | add(0)],
    [NO_MOD | out(1), NO_MOD | add(1), M1 | OUTPUT, FB | out(1), M1 | add(0), NO_MOD | add(0)],
    [NO_MOD | OUTPUT, FB | out(1), M1 | out(1), M1 | add(0), NO_MOD | out(1), M1 | add(0)],
    [FB | out(1), M1 | OUTPUT, NO_MOD | out(1), M1 | add(0), NO_MOD | add(0), NO_MOD | add(0)],
    [NO_MOD | OUTPUT, FB | out(1), M1 | out(1), M1 | add(0), NO_MOD | add(0), NO_MOD | add(0)],
    [FB | out(1), M1 | OUTPUT, NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0)],
    [FB | OUTPUT, NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0), NO_MOD | add(0)],
];

/// The renderers Plaits builds: (operators in the chain, modulation
/// source, additive).
const RENDERERS: [(usize, i32, bool); 8] = [
    (1, SOURCE_EXTERNAL, false),
    (1, SOURCE_EXTERNAL, true),
    (1, SOURCE_NONE, false),
    (1, SOURCE_NONE, true),
    (1, SOURCE_FEEDBACK, false),
    (1, SOURCE_FEEDBACK, true),
    // Feedback loops spanning several operators.
    (3, 2, true),
    (2, 1, true),
];

/// One renderer call of an algorithm.
#[derive(Debug, Clone, Copy)]
pub(super) struct RenderCall {
    /// Operators the call renders, from the current one.
    pub n: usize,
    pub modulation_source: i32,
    pub additive: bool,
    /// Buffers the call reads its modulation from and writes to.
    pub input: usize,
    pub output: usize,
}

const NO_CALL: RenderCall = RenderCall {
    n: 1,
    modulation_source: SOURCE_NONE,
    additive: false,
    input: 0,
    output: 0,
};

const fn has_renderer(n: usize, source: i32, additive: bool) -> bool {
    let mut i = 0;
    while i < RENDERERS.len() {
        let r = RENDERERS[i];
        if r.0 == n && r.1 == source && r.2 == additive {
            return true;
        }
        i += 1;
    }
    false
}

/// Plaits' `Algorithms::Compile`: the calls that render `algorithm`, at
/// the index of the first operator each renders.
const fn compile(algorithm: usize) -> [RenderCall; 6] {
    let opcodes = OPCODES[algorithm];
    let mut calls = [NO_CALL; 6];
    let mut i = 0;
    while i < 6 {
        let opcode = opcodes[i];
        let mut n = 1;
        while i + n < 6 {
            let from = opcodes[i + n - 1];
            let to = (opcodes[i + n] & SOURCE_MASK) >> 4;
            let has_additive = from & ADDITIVE_FLAG != 0;
            let broken = (from & DESTINATION_MASK) != to;
            if has_additive || broken {
                if to == (opcode & DESTINATION_MASK) {
                    // The same modulation reused by the next operators
                    // (algorithms 19 to 25): no chain.
                    n = 1;
                }
                break;
            }
            n += 1;
        }
        let mut attempt = 0;
        let mut found = false;
        while attempt < 2 && !found {
            let out_opcode = opcodes[i + n - 1];
            let additive = out_opcode & ADDITIVE_FLAG != 0;
            let mut source = -3;
            if opcode & SOURCE_MASK == 0 {
                source = SOURCE_NONE;
            } else if opcode & SOURCE_MASK != SOURCE_FEEDBACK_BITS {
                source = SOURCE_EXTERNAL;
            } else {
                let mut j = 0;
                while j < n {
                    if opcodes[i + j] & FEEDBACK_SOURCE_FLAG != 0 {
                        source = j as i32;
                    }
                    j += 1;
                }
            }
            if has_renderer(n, source, additive) {
                calls[i] = RenderCall {
                    n,
                    modulation_source: source,
                    additive,
                    input: ((opcode & SOURCE_MASK) >> 4) as usize,
                    output: (out_opcode & DESTINATION_MASK) as usize,
                };
                found = true;
            } else {
                n = 1;
            }
            attempt += 1;
        }
        assert!(found, "an algorithm with no renderer");
        i += n;
    }
    calls
}

const fn compile_all() -> [[RenderCall; 6]; 32] {
    let mut all = [[NO_CALL; 6]; 32];
    let mut a = 0;
    while a < 32 {
        all[a] = compile(a);
        a += 1;
    }
    all
}

/// Every algorithm's render calls.
pub(super) static RENDER_CALLS: [[RenderCall; 6]; 32] = compile_all();

/// Whether operator `op` (0 = operator 6) of `algorithm` modulates another
/// rather than sounding.
#[inline]
pub(super) fn is_modulator(algorithm: usize, op: usize) -> bool {
    OPCODES[algorithm][op] & DESTINATION_MASK != 0
}

/// Plaits' `RenderOperators<N, SOURCE, ADDITIVE>`: renders a chain of `N`
/// operators into `buffers[output..]`, reading external modulation from
/// `buffers[input..]` (the same buffer may be both: each sample is read
/// before it is written).
#[allow(clippy::too_many_arguments)]
#[inline]
fn render_operators<const N: usize, const SOURCE: i32, const ADDITIVE: bool>(
    ops: &mut [Operator],
    f: &[f32],
    a: &[f32],
    fb_state: &mut [f32; 2],
    fb_amount: i32,
    buffers: &mut [f32],
    input: usize,
    output: usize,
    size: usize,
) {
    let (mut previous_0, mut previous_1) = (0.0, 0.0);
    if SOURCE >= SOURCE_FEEDBACK {
        previous_0 = fb_state[0];
        previous_1 = fb_state[1];
    }

    let mut frequency = [0u32; N];
    let mut phase = [0u32; N];
    let mut amplitude = [0.0f32; N];
    let mut amplitude_increment = [0.0f32; N];

    let scale = 1.0 / size as f32;
    for i in 0..N {
        let fi = if 0.5 < f[i] { 0.5 } else { f[i] };
        frequency[i] = (fi * 4294967296.0) as u32;
        phase[i] = ops[i].phase;
        amplitude[i] = ops[i].amplitude;
        let ai = if 4.0 < a[i] { 4.0 } else { a[i] };
        amplitude_increment[i] = (ai - amplitude[i]) * scale;
    }

    let fb_scale = if fb_amount != 0 {
        (1 << fb_amount) as f32 / 512.0
    } else {
        0.0
    };

    for k in 0..size {
        let mut pm = 0.0;
        if SOURCE >= SOURCE_FEEDBACK {
            pm = (previous_0 + previous_1) * fb_scale;
        } else if SOURCE == SOURCE_EXTERNAL {
            pm = buffers[input + k];
        }
        for i in 0..N {
            phase[i] = phase[i].wrapping_add(frequency[i]);
            pm = sine_pm(phase[i], pm) * amplitude[i];
            amplitude[i] += amplitude_increment[i];
            if i as i32 == SOURCE {
                previous_1 = previous_0;
                previous_0 = pm;
            }
        }
        if ADDITIVE {
            buffers[output + k] += pm;
        } else {
            buffers[output + k] = pm;
        }
    }

    for i in 0..N {
        ops[i].phase = phase[i];
        ops[i].amplitude = amplitude[i];
    }
    if SOURCE >= SOURCE_FEEDBACK {
        fb_state[0] = previous_0;
        fb_state[1] = previous_1;
    }
}

/// Runs one compiled render call. `buffers` holds the voice's buffers
/// back to back, `size` samples each; `offsets` maps a buffer number to its
/// start.
#[allow(clippy::too_many_arguments)]
#[inline]
pub(super) fn render_call(
    call: &RenderCall,
    ops: &mut [Operator],
    f: &[f32],
    a: &[f32],
    fb_state: &mut [f32; 2],
    fb_amount: i32,
    buffers: &mut [f32],
    offsets: &[usize; 4],
    size: usize,
) {
    let (i, o) = (offsets[call.input], offsets[call.output]);
    macro_rules! render {
        ($n:literal, $source:ident, $additive:literal) => {
            render_operators::<$n, $source, $additive>(
                ops, f, a, fb_state, fb_amount, buffers, i, o, size,
            )
        };
    }
    const S2: i32 = 2;
    const S1: i32 = 1;
    match (call.n, call.modulation_source, call.additive) {
        (1, SOURCE_EXTERNAL, false) => render!(1, SOURCE_EXTERNAL, false),
        (1, SOURCE_EXTERNAL, true) => render!(1, SOURCE_EXTERNAL, true),
        (1, SOURCE_NONE, false) => render!(1, SOURCE_NONE, false),
        (1, SOURCE_NONE, true) => render!(1, SOURCE_NONE, true),
        (1, SOURCE_FEEDBACK, false) => render!(1, SOURCE_FEEDBACK, false),
        (1, SOURCE_FEEDBACK, true) => render!(1, SOURCE_FEEDBACK, true),
        (3, S2, true) => render!(3, S2, true),
        (2, S1, true) => render!(2, S1, true),
        // `compile` only emits the renderers above.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_algorithm_renders_all_six_operators() {
        for (a, calls) in RENDER_CALLS.iter().enumerate() {
            let mut i = 0;
            while i < 6 {
                assert!(RENDERERS.contains(&(
                    calls[i].n,
                    calls[i].modulation_source,
                    calls[i].additive
                )));
                i += calls[i].n;
            }
            assert_eq!(i, 6, "algorithm {}", a + 1);
        }
    }
}

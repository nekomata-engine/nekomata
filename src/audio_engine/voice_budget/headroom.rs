//! The voice headroom measurement (`just bench-headroom`): how many voices
//! the mixer could play on this machine before it leaves its budget, for a
//! light sound and for the heaviest ones. It answers where the voice limit,
//! `MAX_VOICES`, could go, so it needs a pool past that limit: the
//! `voice-headroom` feature builds one. It passes or fails nothing.

use super::{Cost, Held, run_held};
#[cfg(feature = "synth-bench")]
use super::{Gate, SAMPLE_RATE, VOICE_BUDGET};
#[cfg(feature = "synth-bench")]
use crate::audio_engine::MAX_VOICES;
#[cfg(feature = "synth-bench")]
use crate::plaits::Model;

/// Seconds of audio each count of voices renders. The notes that replace
/// the oldest voices have ids of their own for 3.8 s, so none is reused.
const SECONDS: usize = 2;

/// The first count measured; the next ones double it.
const FIRST: usize = 16;

/// The models whose heavy voices are counted without `--model`: the
/// default one, the dearest on a phone's slow cores (`STRING`) and the
/// dearest on fast cores (`FM2`).
#[cfg(feature = "synth-bench")]
const HEAVY: [Model; 3] = [Model::Va, Model::String, Model::Fm2];

/// The cost of `voices` voices of `held`, in buffers of `frames` frames.
fn cost(held: Held, voices: usize, frames: usize) -> Cost {
    let mut times = Vec::new();
    run_held(held, voices, SECONDS, frames, |_, t| times.push(t));
    Cost::of(&times, frames)
}

/// The most voices, up to `ceiling`, for which `within` holds, to about 3%:
/// doubles from [`FIRST`] until it doesn't, then halves the gap. 0 when
/// even one voice is too many. A count is asked about twice before it is
/// taken as too many, so one passing slowdown doesn't end the climb.
fn most_within(ceiling: usize, mut within: impl FnMut(usize) -> bool) -> usize {
    let mut holds = |n| within(n) || within(n);
    let mut most = 0;
    let mut next = FIRST.min(ceiling);
    let mut too_many = loop {
        if !holds(next) {
            break next;
        }
        most = next;
        if most == ceiling {
            return most;
        }
        next = (most * 2).min(ceiling);
    };
    while too_many - most > (most / 32).max(1) {
        let middle = most + (too_many - most) / 2;
        if holds(middle) {
            most = middle;
        } else {
            too_many = middle;
        }
    }
    most
}

/// Counts the voices of each sound that stay within `gate`'s budget in
/// buffers of `frames` frames, and prints every count tried and then the
/// results. With `only`, the heavy sound is that model's alone.
#[cfg(feature = "synth-bench")]
pub(crate) fn report(frames: usize, gate: Gate, only: Option<Model>) {
    println!(
        "Voice headroom: the most voices within {} of real time, {frames}-frame buffers ({:.1} ms)",
        gate.budget_text(),
        frames as f64 * 1000.0 / SAMPLE_RATE as f64,
    );
    let mut sounds = vec![(Held::Light, "light: 1 part of VA, no sends".to_string())];
    let models = only.map_or(HEAVY.to_vec(), |m| vec![m]);
    sounds.extend(models.into_iter().map(|m| {
        let name = m.lua_name();
        (Held::Busiest(m), format!("heavy: 2 parts of {name}"))
    }));
    sounds.push((Held::Sampled, "heavy: 2 stereo looping samples".into()));

    // The first render pays for a cold machine; it counts for nothing.
    cost(Held::Light, VOICE_BUDGET, frames);
    let results: Vec<(String, usize)> = sounds
        .into_iter()
        .map(|(held, what)| {
            println!("\n{what}");
            let most = most_within(MAX_VOICES, |voices| {
                let cost = cost(held, voices, frames);
                let within = gate.allows(&cost);
                let over = if within { "" } else { "  OVER" };
                println!("{}{over}", cost.line(&format!("  {voices} voices")));
                within
            });
            (what, most)
        })
        .collect();

    println!("\nMost voices within {}:", gate.budget_text());
    for (what, most) in results {
        let more = if most == MAX_VOICES {
            " or more (the most this can count)"
        } else {
            ""
        };
        println!("  {what:<34} {most:>5}{more}");
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BUFFER_FRAMES, active_voices};
    use super::*;

    #[test]
    fn finds_the_most_voices_to_about_three_percent() {
        for limit in [1, 5, 15, 16, 17, 31, 40, 100, 333, 800] {
            let most = most_within(1024, |n| n <= limit);
            assert!(most <= limit, "{most} voices is over {limit}");
            assert!(limit - most <= limit / 32, "{most} is far below {limit}");
        }
    }

    #[test]
    fn stops_at_the_ceiling_and_at_none() {
        assert_eq!(most_within(1000, |_| true), 1000);
        assert_eq!(most_within(8, |_| true), 8);
        assert_eq!(most_within(1024, |_| false), 0);
    }

    #[test]
    fn one_passing_slowdown_does_not_end_the_climb() {
        let mut asked = 0;
        let most = most_within(1024, |_| {
            asked += 1;
            asked != 2
        });
        assert_eq!(most, 1024);
    }

    #[test]
    fn every_voice_counted_sounds_throughout() {
        for held in [Held::Light, Held::Sampled] {
            // More than the voice budget: the count is the measurement's.
            run_held(held, 24, SECONDS, BUFFER_FRAMES, |e, _| {
                assert_eq!(active_voices(e), 24);
            });
        }
    }

    #[test]
    fn a_light_voice_is_one_part_that_feeds_no_send() {
        let e = Held::Light.engine();
        Held::Light.start(&e, 3);
        let mut buf = vec![0.0; BUFFER_FRAMES * 2];
        super::super::render_buffer(&e, &mut buf);
        let held = e.held_parts();
        assert_eq!(held.len(), 3);
        assert!(held.iter().all(|(_, _, parts)| parts.len() == 1));
        assert!(buf.iter().any(|s| *s != 0.0), "the voices sound");
        // SAFETY: nothing renders now.
        let reverb = unsafe { &*e.reverb.get() };
        assert!(reverb.as_ref().is_some_and(|r| !r.is_ringing()));
    }

    #[test]
    fn a_count_costs_its_seconds_of_audio() {
        assert_eq!(cost(Held::Light, 1, 480).seconds, SECONDS as f64);
    }
}

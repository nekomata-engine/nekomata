//! Randomize and Mutate: they roll the selected part's sound and nothing
//! else of the instrument, except what a [`Lock`] keeps. No drawing.
//!
//! What they roll is the model (Randomize only), its three controls, the
//! transpose, the **level envelope**'s shape (Randomize only) and times,
//! and how far and how fast the part's pitch envelope moves.

use super::instrument_doc::{At, Document, Field, InstrumentDoc, LEVEL_SLOT, ModChoice, PartDoc};
use crate::effect::Xorshift32;
use crate::modulator::{EnvSpec, FOREVER, ModDest, ModKind, ModShape, ModSlots, ModSpec};
use crate::plaits::Model;

/// A value of the selected part that Randomize and Mutate roll, which a
/// lock keeps as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lock {
    /// The part's model.
    Model,
    /// A model control or the transpose: one of [`Lock::FIELDS`].
    Field(Field),
    /// The level envelope's shape.
    Shape,
    /// One of the level envelope's [`Lock::LEVEL`] fields.
    Level(Field),
    /// How far the pitch envelope moves the pitch.
    PitchAmount,
    /// How long the pitch envelope takes ([`sweep_time`]).
    PitchTime,
}

impl Lock {
    /// The rolled fields that aren't a modulator's.
    pub(crate) const FIELDS: [Field; 4] = [
        Field::Harmonics,
        Field::Timbre,
        Field::Morph,
        Field::Transpose,
    ];
    /// The level envelope's rolled fields.
    pub(crate) const LEVEL: [Field; 5] = [
        Field::ModAttack,
        Field::ModHold,
        Field::ModDecay,
        Field::ModSustain,
        Field::ModRelease,
    ];

    /// The lock that keeps the value `field`'s encoder turns on `doc`'s
    /// selected part and modulator, if Randomize and Mutate roll it.
    pub(crate) fn of(doc: &Document, field: Field) -> Option<Self> {
        let at = doc.at();
        let part = doc.patch().part(at.part);
        let lock = match field {
            _ if Lock::FIELDS.contains(&field) => Some(Lock::Field(field)),
            _ => Lock::of_modulator(part.mods.as_ref()?, at.slot, field),
        };
        lock.filter(|lock| lock.applies_to(part))
    }

    /// The lock that keeps `field` of the modulator in `slot`.
    fn of_modulator(mods: &ModSlots, slot: usize, field: Field) -> Option<Self> {
        let m = mods.iter().nth(slot)?;
        if slot == LEVEL_SLOT {
            return Lock::LEVEL.contains(&field).then_some(Lock::Level(field));
        }
        if pitch_slot(mods) != Some(slot) {
            return None;
        }
        match field {
            Field::ModAmount => Some(Lock::PitchAmount),
            _ if field == sweep_time(m) => Some(Lock::PitchTime),
            _ => None,
        }
    }

    /// Whether `part` has the value the lock keeps.
    /// A sample part has no model or model controls.
    pub(crate) fn applies_to(self, part: &PartDoc) -> bool {
        match self {
            Lock::Model | Lock::Field(Field::Harmonics | Field::Timbre | Field::Morph) => {
                part.sample.is_none()
            }
            Lock::PitchTime => pitch_time(part).is_some(),
            Lock::Field(_) | Lock::Shape | Lock::Level(_) | Lock::PitchAmount => true,
        }
    }
}

/// The field of `part`'s pitch envelope that says how long it takes, if
/// it has one: what [`Lock::PitchTime`] keeps.
pub(super) fn pitch_time(part: &PartDoc) -> Option<Field> {
    let mods = part.mods.as_ref()?;
    mods.iter().nth(pitch_slot(mods)?).map(sweep_time)
}

/// The slot of the first pitch envelope, the one that is rolled.
fn pitch_slot(mods: &ModSlots) -> Option<usize> {
    mods.iter().position(ModSpec::is_pitch_envelope)
}

/// The part of a field's sweep Randomize draws from, so a roll stays
/// playable: short envelopes, and a transpose within an octave.
fn random_range(field: Field) -> (f32, f32) {
    match field {
        Field::Transpose => (0.25, 0.75),
        // 0 to 180 ms.
        Field::ModAttack | Field::ModHold => (0.0, 0.3),
        // 20 to 720 ms.
        Field::ModDecay | Field::ModRelease => (0.1, 0.6),
        _ => (0.0, 1.0),
    }
}

/// Randomize: every draw is taken whether or not its value is locked, so
/// locking one doesn't change what the others roll.
pub(super) fn randomize(p: &mut InstrumentDoc, at: At, locks: &[Lock], seed: u32) {
    let level = At {
        slot: LEVEL_SLOT,
        ..at
    };
    let mut rng = Xorshift32::new(seed);
    for field in Lock::FIELDS {
        let v = draw(&mut rng, p, at, field);
        if rolls(Lock::Field(field), p.part(at.part), locks) {
            p.set_at(at, field, v);
        }
    }
    let shape = pick(&mut rng, ModShape::LUA_CONSTS).2;
    if rolls(Lock::Shape, p.part(at.part), locks) {
        reshape_level(p, level, shape, locks);
    }
    for field in Lock::LEVEL {
        let v = draw(&mut rng, p, level, field);
        if rolls(Lock::Level(field), p.part(at.part), locks) {
            p.set_at(level, field, v);
        }
    }
    roll_pitch(p, at, locks, &mut rng);
    // Drawn last: a small seed's first draws are small.
    let model = *pick(&mut rng, Model::ALL);
    if rolls(Lock::Model, p.part(at.part), locks) {
        p.part_mut(at.part).model = model;
    }
}

/// Rolls the part's pitch envelope, half of the time as one that moves
/// nothing. A part with none is given one the other half, unless it has no
/// free slot or its amount is locked where it is, at nothing.
fn roll_pitch(p: &mut InstrumentDoc, at: At, locks: &[Lock], rng: &mut Xorshift32) {
    let moves = rng.next_f32() < 0.5;
    let (amount, time) = (rng.next_f32(), rng.next_f32());
    let amount_rolls = !locks.contains(&Lock::PitchAmount);
    let Some(mods) = p.part_mut(at.part).mods.as_mut() else {
        return;
    };
    let had = pitch_slot(mods);
    let added = || (moves && amount_rolls && mods.push(still_slide())).then(|| mods.count() - 1);
    let Some(slot) = had.or_else(added) else {
        return;
    };
    let pitch = At { slot, ..at };
    if amount_rolls {
        let v = match moves {
            true => from_range(amount, p, pitch, Field::ModAmount),
            false => 0.0,
        };
        // A roll that moves the pitch moves it by a semitone at least.
        let v = if moves && v == 0.0 { 1.0 } else { v };
        p.set_at(pitch, Field::ModAmount, v);
    }
    // A lock keeps the time of an envelope, not of one just added.
    if had.is_none() || !locks.contains(&Lock::PitchTime) {
        let field = p.part(at.part).modulator(slot).map(sweep_time);
        let field = field.expect("the pitch envelope's slot is filled");
        // Any time is on the same sweep, and an attack rolls a short one.
        let v = from_range(time, p, pitch, Field::ModDecay);
        p.set_at(pitch, field, v);
    }
}

/// A pitch envelope that gets where it goes and stays, as a slide does,
/// before it is given an amount and a time.
fn still_slide() -> ModSpec {
    let env = EnvSpec {
        attack_ms: 0.0,
        hold_ms: FOREVER.1,
        decay_ms: 0.0,
        ..EnvSpec::default_ahd()
    };
    ModSpec::envelope(ModShape::Ahd, env, ModDest::Pitch, 0.0)
}

/// The field that says how long pitch envelope `m` takes to move: its
/// attack when it then stays there, as a slide does, or its decay.
fn sweep_time(m: &ModSpec) -> Field {
    match m.kind {
        ModKind::Envelope { env, .. } if env.hold_ms.is_infinite() => Field::ModAttack,
        _ => Field::ModDecay,
    }
}

/// A random value for `field` from its [`random_range`], snapped.
fn draw(rng: &mut Xorshift32, p: &InstrumentDoc, at: At, field: Field) -> f32 {
    from_range(rng.next_f32(), p, at, field)
}

/// The snapped value `u` (`0.0..1.0`) along `field`'s [`random_range`].
fn from_range(u: f32, p: &InstrumentDoc, at: At, field: Field) -> f32 {
    let (lo, hi) = random_range(field);
    p.scale_at(at, field).value_at(lo + u * (hi - lo), true)
}

fn pick<'a, T>(rng: &mut Xorshift32, from: &'a [T]) -> &'a T {
    &from[(rng.next_f32() * from.len() as f32) as usize % from.len()]
}

/// Whether a roll changes the value `lock` keeps on `part`: only an ADSR
/// level envelope has a sustain and a release to hear.
fn rolls(lock: Lock, part: &PartDoc, locks: &[Lock]) -> bool {
    let heard = match lock {
        Lock::Level(Field::ModSustain | Field::ModRelease) => part
            .modulator(LEVEL_SLOT)
            .is_some_and(|m| ModChoice::of(m) == ModChoice::Envelope(ModShape::Adsr)),
        _ => true,
    };
    heard && lock.applies_to(part) && !locks.contains(&lock)
}

/// Gives the level envelope `shape`, as the editor's buttons do, but
/// keeping a locked decay and release.
fn reshape_level(p: &mut InstrumentDoc, level: At, shape: ModShape, locks: &[Lock]) {
    let locked: Vec<(Field, f32)> = [Field::ModDecay, Field::ModRelease]
        .into_iter()
        .filter(|field| locks.contains(&Lock::Level(*field)))
        .map(|field| (field, p.get_at(level, field)))
        .collect();
    let mods = p.part_mut(level.part).mods.as_mut();
    if let Some(m) = mods.and_then(|mods| mods.get_mut(level.slot)) {
        *m = ModChoice::Envelope(shape).reshape(*m);
    }
    for (field, value) in locked {
        p.set_at(level, field, value);
    }
}

/// How far Mutate moves a value at most, in sweep positions.
const MUTATE_SWEEP: f32 = 0.06;

/// Mutate: like [`randomize`], draws for locked values too. A part whose
/// pitch no envelope moves keeps it still.
pub(super) fn mutate(p: &mut InstrumentDoc, at: At, locks: &[Lock], seed: u32) {
    let mut rng = Xorshift32::new(seed);
    let level = At {
        slot: LEVEL_SLOT,
        ..at
    };
    for field in Lock::FIELDS {
        nudge(&mut rng, p, at, field, Lock::Field(field), locks);
    }
    for field in Lock::LEVEL {
        nudge(&mut rng, p, level, field, Lock::Level(field), locks);
    }
    let mods = p.part(at.part).mods;
    let Some((slot, m)) = mods.as_ref().and_then(|mods| {
        let slot = pitch_slot(mods)?;
        Some((slot, *mods.iter().nth(slot)?))
    }) else {
        return;
    };
    if m.amount != 0.0 {
        let pitch = At { slot, ..at };
        let time = sweep_time(&m);
        nudge(
            &mut rng,
            p,
            pitch,
            Field::ModAmount,
            Lock::PitchAmount,
            locks,
        );
        nudge(&mut rng, p, pitch, time, Lock::PitchTime, locks);
    }
}

/// Moves `field` a little along its sweep, unless `lock` keeps it. A value
/// past the sweep's ends stays: the nearest one on it can be far away.
fn nudge(
    rng: &mut Xorshift32,
    p: &mut InstrumentDoc,
    at: At,
    field: Field,
    lock: Lock,
    locks: &[Lock],
) {
    let by = (rng.next_f32() * 2.0 - 1.0) * MUTATE_SWEEP;
    let scale = p.scale_at(at, field);
    let value = p.get_at(at, field);
    let sweep = scale.value_at(0.0, false)..=scale.value_at(1.0, false);
    if rolls(lock, p.part(at.part), locks) && sweep.contains(&value) {
        p.set_at(at, field, scale.value_at(scale.to_n(value) + by, false));
    }
}

#[cfg(test)]
mod tests {
    use super::super::instrument_doc::{Command, apply, open_in};
    use super::*;

    /// Two parts that set everything a roll must leave alone. The first is
    /// in the short form, the second has its modulators listed.
    const TWO_PARTS: &str = "return {
        freq = 330, volume = 0.6, reverb = 0.3, delay_send = 0.2, pan = 0.25,
        parts = {
            { model = synth.VA, harmonics = 0.5, timbre = 0.25, morph = 1, transpose = 7,
              detune = 9, delay = 20, filter = synth.LOWPASS, cutoff = 0.4, resonance = 0.3,
              amp = 0.9, pan = -0.5, aux = 0.1, degrade = 0.2, low_pass_gate = true,
              gate_decay = 0.7, gate_color = 0.6, shape = synth.ADSR, attack = 50, hold = 30,
              decay = 300, sustain = 0.5, release = 200, slide = 12, slide_ms = 80 },
            { model = synth.FM2, harmonics = 0.5, timbre = 0.25, morph = 1, transpose = 7, pan = 0.5,
              mods = {
                { shape = synth.ADSR, attack = 50, hold = 30, decay = 300, sustain = 0.5,
                  release = 200, amount = 0.8 },
                { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.3 },
                { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 0, decay = 80 },
                { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.4, attack = 50, decay = 200 } } },
        } }";

    fn document(text: &str, commands: &[Command]) -> Document {
        let doc = Document::new(open_in(text, None).unwrap_or_else(|e| panic!("{text}: {e}")));
        commands.iter().cloned().fold(doc, apply)
    }

    /// Part `part` of `text` after `commands` on it.
    fn rolled(text: &str, part: usize, commands: &[Command]) -> PartDoc {
        let doc = document(text, &[Command::SelectPart(part)]);
        let doc = commands.iter().cloned().fold(doc, apply);
        doc.patch().part(part).clone()
    }

    /// `part`'s modulators, as the file holds them.
    fn mods(part: &PartDoc) -> Vec<ModSpec> {
        part.mods.expect("a mods list").iter().copied().collect()
    }

    /// A level envelope's shape and its five times.
    fn level(part: &PartDoc) -> (ModShape, [f32; 5]) {
        let m = mods(part)[0];
        assert!(m.is_level_envelope(), "{m:?}");
        let ModKind::Envelope { shape, env } = m.kind else {
            unreachable!()
        };
        let times = [
            env.attack_ms,
            env.hold_ms,
            env.decay_ms,
            env.sustain,
            env.release_ms,
        ];
        (shape, times)
    }

    fn pitch_envelopes(part: &PartDoc) -> Vec<ModSpec> {
        mods(part)
            .into_iter()
            .filter(ModSpec::is_pitch_envelope)
            .collect()
    }

    /// `n` seeds as far apart as the clock's.
    fn seeds(n: u32) -> impl Iterator<Item = u32> {
        (1..=n).map(|i| i.wrapping_mul(0x9e37_79b9))
    }

    /// How many of `parts` differ from each other in what `value` reads.
    fn distinct<T: PartialEq>(parts: &[PartDoc], value: impl Fn(&PartDoc) -> T) -> usize {
        let mut seen = Vec::new();
        for v in parts.iter().map(value) {
            if !seen.contains(&v) {
                seen.push(v);
            }
        }
        seen.len()
    }

    #[test]
    fn randomize_rolls_the_part_s_model_controls_transpose_and_level_envelope() {
        for part in [0, 1] {
            let parts: Vec<PartDoc> = seeds(60)
                .map(|seed| rolled(TWO_PARTS, part, &[Command::Randomize(seed)]))
                .collect();
            assert!(distinct(&parts, |p| p.model) > 10);
            for read in [
                |p: &PartDoc| p.harmonics,
                |p: &PartDoc| p.timbre,
                |p: &PartDoc| p.morph,
                |p: &PartDoc| p.transpose,
                |p: &PartDoc| level(p).1[0],
                |p: &PartDoc| level(p).1[1],
                |p: &PartDoc| level(p).1[2],
            ] {
                assert!(distinct(&parts, read) > 5, "part {part}");
            }
            assert_eq!(distinct(&parts, |p| level(p).0), 3, "every shape rolls");
            let adsr: Vec<PartDoc> = parts
                .iter()
                .filter(|p| level(p).0 == ModShape::Adsr)
                .cloned()
                .collect();
            assert!(distinct(&adsr, |p| level(p).1[3]) > 5, "sustain");
            assert!(distinct(&adsr, |p| level(p).1[4]) > 5, "release");
            // An octave either way, in semitones.
            assert!(
                parts
                    .iter()
                    .all(|p| p.transpose.abs() <= 12.0 && p.transpose.fract() == 0.0)
            );
        }
    }

    /// Whether an envelope moves what it aims at.
    fn moves(m: &ModSpec) -> bool {
        m.amount != 0.0
    }

    #[test]
    fn half_of_the_rolls_give_a_part_without_a_pitch_envelope_one() {
        let text = "return { model = synth.VA, decay = 90 }";
        let parts: Vec<PartDoc> = seeds(400)
            .map(|seed| rolled(text, 0, &[Command::Randomize(seed)]))
            .collect();
        let with: Vec<ModSpec> = parts.iter().flat_map(pitch_envelopes).collect();
        assert!((160..=240).contains(&with.len()), "{} of 400", with.len());
        assert!(with.iter().all(moves), "an added envelope moves the pitch");
        // Up for a coin or a jump, down for a laser.
        assert!(with.iter().any(|m| m.amount >= 7.0));
        assert!(with.iter().any(|m| m.amount <= -7.0));
        for part in &parts {
            assert_eq!(mods(part).len(), 1 + pitch_envelopes(part).len());
        }
        // As the slide was: it gets there and stays.
        for m in &with {
            let ModKind::Envelope { shape, env } = m.kind else {
                unreachable!()
            };
            assert_eq!((shape, env.hold_ms), (ModShape::Ahd, f32::INFINITY));
            assert!((20.0..=720.0).contains(&env.attack_ms), "{env:?}");
        }
    }

    #[test]
    fn a_roll_reuses_the_part_s_pitch_envelope_or_makes_it_move_nothing() {
        for part in [0, 1] {
            let pitches: Vec<Vec<ModSpec>> = seeds(200)
                .map(|seed| pitch_envelopes(&rolled(TWO_PARTS, part, &[Command::Randomize(seed)])))
                .collect();
            assert!(pitches.iter().all(|p| p.len() == 1), "part {part}");
            let moving = pitches.iter().filter(|p| moves(&p[0])).count();
            assert!((70..=130).contains(&moving), "part {part}: {moving} of 200");
        }
    }

    #[test]
    fn a_reused_pitch_envelope_keeps_its_contour() {
        // The second part's falls in 80 ms, from a zero attack.
        for seed in seeds(20) {
            let part = rolled(TWO_PARTS, 1, &[Command::Randomize(seed)]);
            let ModKind::Envelope { shape, env } = pitch_envelopes(&part)[0].kind else {
                unreachable!()
            };
            assert_eq!(
                (shape, env.attack_ms, env.hold_ms),
                (ModShape::Ahd, 0.0, 0.0)
            );
            assert!((20.0..=720.0).contains(&env.decay_ms), "{env:?}");
        }
    }

    #[test]
    fn a_part_with_no_free_slot_gets_no_pitch_envelope() {
        let lfo = "{ lfo = synth.LFO_SINE, rate = 5, dest = synth.TIMBRE, amount = 0.3 }";
        let text = format!(
            "return {{ model = synth.VA, mods = {{ {{ shape = synth.AHD }}, {lfo}, {lfo}, {lfo} }} }}"
        );
        for seed in seeds(20) {
            let part = rolled(&text, 0, &[Command::Randomize(seed)]);
            assert_eq!(
                mods(&part)[1..],
                mods(&open_in(&text, None).unwrap().first)[1..]
            );
        }
    }

    /// `doc` with what a roll changes in `part` put back to `before`'s:
    /// equal to `before` when nothing else moved.
    fn without_roll(doc: &Document, part: usize, before: &InstrumentDoc) -> InstrumentDoc {
        let mut doc = doc.patch().clone();
        let was = before.part(part).clone();
        let now = doc.part_mut(part);
        assert_eq!(mods(now).len(), mods(&was).len());
        *now = PartDoc {
            model: was.model,
            harmonics: was.harmonics,
            timbre: was.timbre,
            morph: was.morph,
            transpose: was.transpose,
            ..now.clone()
        };
        let pitch = pitch_slot(&was.mods.unwrap()).unwrap();
        for slot in [0, pitch] {
            let m = mods(&was)[slot];
            let rolled = now.mods.as_mut().unwrap().get_mut(slot).unwrap();
            // The level envelope's amount isn't rolled.
            if slot == 0 {
                assert_eq!(rolled.amount, m.amount);
            }
            *rolled = m;
        }
        doc
    }

    #[test]
    fn a_roll_leaves_the_instrument_the_other_part_and_other_modulators() {
        for part in [0, 1] {
            let before = open_in(TWO_PARTS, None).unwrap();
            for seed in seeds(50) {
                for roll in [Command::Randomize(seed), Command::Mutate(seed)] {
                    let doc = document(TWO_PARTS, &[Command::SelectPart(part), roll.clone()]);
                    assert_ne!(*doc.patch(), before, "{roll:?} rolls");
                    assert_eq!(without_roll(&doc, part, &before), before, "{roll:?}");
                }
            }
        }
    }

    #[test]
    fn a_sample_part_keeps_its_sample_and_rolls_its_envelope() {
        let text = "return { sample = \"kick\", start = 0.2, slices = 4 }";
        for seed in seeds(20) {
            let part = rolled(text, 0, &[Command::Randomize(seed)]);
            assert_eq!(part.sample.as_deref(), Some("kick"));
            assert_eq!((part.start, part.slices), (0.2, 4));
            assert_ne!(level(&part).1, [0.0, 0.0, 0.0, 1.0, 1000.0]);
        }
    }

    /// Where `field`'s encoder points on part `part`'s modulator `slot`.
    fn knob(p: &InstrumentDoc, part: usize, slot: usize, field: Field) -> f32 {
        p.knob_n(At { part, slot }, field)
    }

    #[test]
    fn mutate_nudges_what_randomize_rolls_and_keeps_the_model_and_shape() {
        for part in [0, 1] {
            let before = open_in(TWO_PARTS, None).unwrap();
            let pitch = pitch_slot(&before.part(part).mods.unwrap()).unwrap();
            let time = [Field::ModAttack, Field::ModDecay][part];
            let mut values: Vec<(usize, Field)> = Lock::FIELDS.map(|f| (0, f)).into();
            values.extend(Lock::LEVEL.map(|f| (0, f)));
            values.extend([(pitch, Field::ModAmount), (pitch, time)]);
            let mut moved = vec![0; values.len()];
            for seed in seeds(50) {
                let commands = [Command::SelectPart(part), Command::Mutate(seed)];
                let doc = document(TWO_PARTS, &commands);
                let after = doc.patch().part(part);
                assert_eq!(after.model, before.part(part).model);
                assert_eq!(level(after).0, ModShape::Adsr);
                for (i, &(slot, field)) in values.iter().enumerate() {
                    let was = knob(&before, part, slot, field);
                    let by = (knob(doc.patch(), part, slot, field) - was).abs();
                    assert!(by <= 0.061, "{field:?} moved {by}");
                    moved[i] += usize::from(by > 0.0);
                }
            }
            for (n, value) in moved.iter().zip(&values) {
                // Morph starts at its end, so half its nudges do nothing.
                assert!(*n > 15, "{value:?} moved {n} times of 50");
            }
        }
    }

    #[test]
    fn mutate_adds_no_pitch_envelope_and_leaves_a_still_one() {
        let still = "return { model = synth.VA, mods = { { shape = synth.AHD }, \
                     { shape = synth.AHD, dest = synth.PITCH, amount = 0, attack = 30 } } }";
        for seed in seeds(20) {
            let part = rolled("return { model = synth.VA }", 0, &[Command::Mutate(seed)]);
            assert_eq!(mods(&part).len(), 1);
            let part = rolled(still, 0, &[Command::Mutate(seed)]);
            assert_eq!(
                mods(&part)[1],
                mods(&open_in(still, None).unwrap().first)[1]
            );
        }
    }

    #[test]
    fn mutate_leaves_a_value_past_its_encoder_s_sweep() {
        let text = "return { model = synth.VA, transpose = 36, mods = { \
                    { shape = synth.AHD, hold = synth.FOREVER, decay = 9000 } } }";
        for seed in seeds(20) {
            let part = rolled(text, 0, &[Command::Mutate(seed)]);
            let (_, [_, hold, decay, ..]) = level(&part);
            assert_eq!((part.transpose, hold, decay), (36.0, f32::INFINITY, 9000.0));
        }
    }

    #[test]
    fn a_locked_value_never_changes() {
        let every = [Lock::Model, Lock::Shape, Lock::PitchAmount, Lock::PitchTime]
            .into_iter()
            .chain(Lock::FIELDS.map(Lock::Field))
            .chain(Lock::LEVEL.map(Lock::Level));
        for lock in every {
            for part in [0, 1] {
                let before = open_in(TWO_PARTS, None).unwrap();
                let slot = pitch_slot(&before.part(part).mods.unwrap()).unwrap();
                let value = |p: &InstrumentDoc| {
                    let first = At { part, slot: 0 };
                    let pitch = At { part, slot };
                    match lock {
                        Lock::Model => p.part(part).model as i32 as f32,
                        Lock::Shape => level(p.part(part)).0 as i32 as f32,
                        Lock::Field(f) | Lock::Level(f) => p.get_at(first, f),
                        Lock::PitchAmount => p.get_at(pitch, Field::ModAmount),
                        Lock::PitchTime => {
                            p.get_at(pitch, [Field::ModAttack, Field::ModDecay][part])
                        }
                    }
                };
                for seed in seeds(30) {
                    for roll in [Command::Randomize, Command::Mutate] {
                        let commands = [
                            Command::SelectPart(part),
                            Command::ToggleLock(lock),
                            roll(seed),
                            roll(seed ^ 1),
                            roll(seed ^ 2),
                        ];
                        let doc = document(TWO_PARTS, &commands);
                        assert_eq!(value(doc.patch()), value(&before), "{lock:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_locked_decay_stays_when_the_shape_rolls() {
        let decay = Lock::Level(Field::ModDecay);
        for seed in seeds(30) {
            let commands = [Command::ToggleLock(decay), Command::Randomize(seed)];
            let part = rolled("return { model = synth.BASS_DRUM }", 0, &commands);
            assert_eq!(level(&part).1[2], 0.0);
        }
    }

    #[test]
    fn a_locked_amount_of_nothing_adds_no_pitch_envelope() {
        for seed in seeds(20) {
            let commands = [
                Command::ToggleLock(Lock::PitchAmount),
                Command::Randomize(seed),
            ];
            let part = rolled("return { model = synth.VA }", 0, &commands);
            assert_eq!(pitch_envelopes(&part), []);
        }
    }

    #[test]
    fn locking_a_value_leaves_the_others_rolls_alone() {
        let roll = Command::Randomize(11);
        let free = document(TWO_PARTS, std::slice::from_ref(&roll));
        let lock = Command::ToggleLock(Lock::Field(Field::Timbre));
        let locked = document(TWO_PARTS, &[lock, roll]);
        let mut expected = free.patch().clone();
        expected.first.timbre = 0.25;
        assert_ne!(*free.patch(), expected);
        assert_eq!(*locked.patch(), expected);
    }

    #[test]
    fn a_lock_toggles_and_is_no_instrument_edit() {
        let lock = Lock::Level(Field::ModDecay);
        let doc = document(TWO_PARTS, &[Command::ToggleLock(lock)]);
        assert!(doc.is_locked(lock));
        assert!(!doc.is_locked(Lock::Model));
        assert!(!doc.can_undo());
        assert!(!apply(doc, Command::ToggleLock(lock)).is_locked(lock));
    }

    /// The document after `commands` on `doc`.
    fn after(doc: &Document, commands: &[Command]) -> Document {
        commands.iter().cloned().fold(doc.clone(), apply)
    }

    /// Whether each part of `doc` has its transpose locked.
    fn transposes_locked(doc: &Document) -> Vec<bool> {
        (0..doc.patch().part_count())
            .map(|part| after(doc, &[Command::SelectPart(part)]).is_locked(TRANSPOSE))
            .collect()
    }

    const TRANSPOSE: Lock = Lock::Field(Field::Transpose);

    #[test]
    fn a_lock_keeps_the_value_of_its_own_part_only() {
        let doc = document(TWO_PARTS, &[Command::ToggleLock(TRANSPOSE)]);
        assert_eq!(transposes_locked(&doc), [true, false]);
        let rolled = after(&doc, &[Command::SelectPart(1), Command::Randomize(11)]);
        assert_ne!(rolled.patch().part(1).transpose, 7.0);
        // Unlocking the other part's leaves this one locked.
        let toggle = Command::ToggleLock(TRANSPOSE);
        let doc = after(&doc, &[Command::SelectPart(1), toggle.clone(), toggle]);
        assert_eq!(transposes_locked(&doc), [true, false]);
    }

    #[test]
    fn a_lock_stays_with_its_part_when_the_other_is_removed_and_through_undo() {
        let locked = document(
            TWO_PARTS,
            &[Command::SelectPart(1), Command::ToggleLock(TRANSPOSE)],
        );
        // The second part becomes the first, and keeps its lock.
        let alone = after(&locked, &[Command::SelectPart(0), Command::RemovePart]);
        assert_eq!(transposes_locked(&alone), [true]);
        let back = after(&alone, &[Command::Undo]);
        assert_eq!(transposes_locked(&back), [false, true]);
        let reverted = after(&alone, &[Command::Revert]);
        assert_eq!(transposes_locked(&reverted), [false, true]);
        let removed = after(&locked, &[Command::RemovePart]);
        assert_eq!(transposes_locked(&removed), [false]);
    }

    #[test]
    fn a_part_that_is_pasted_or_added_starts_unlocked() {
        let doc = document(TWO_PARTS, &[Command::ToggleLock(TRANSPOSE)]);
        let copied = Box::new(doc.patch().part(1).clone());
        let pasted = after(&doc, &[Command::PastePart(copied)]);
        assert_eq!(transposes_locked(&pasted), [false, false]);
        let undone = after(&pasted, &[Command::Undo]);
        assert_eq!(transposes_locked(&undone), [true, false]);
        // A part added where a locked one was.
        let both = after(
            &doc,
            &[Command::SelectPart(1), Command::ToggleLock(TRANSPOSE)],
        );
        let added = after(&both, &[Command::RemovePart, Command::AddPart]);
        assert_eq!(transposes_locked(&added), [true, false]);
        let preset = super::super::factory_presets::library()[0];
        let replaced = after(&both, &[Command::FactoryPreset(preset)]);
        assert!(!transposes_locked(&replaced).contains(&true));
    }

    #[test]
    fn a_roll_is_the_same_for_a_seed_and_one_undo_takes_it_back() {
        for part in [0, 1] {
            for roll in [Command::Randomize, Command::Mutate] {
                let select = Command::SelectPart(part);
                let a = document(TWO_PARTS, &[select.clone(), roll(7)]);
                let b = document(TWO_PARTS, &[select.clone(), roll(7)]);
                let c = document(TWO_PARTS, &[select, roll(8)]);
                assert_eq!(a.patch(), b.patch());
                assert_ne!(a.patch(), c.patch());
                let undone = apply(a, Command::Undo);
                assert_eq!(*undone.patch(), open_in(TWO_PARTS, None).unwrap());
                assert!(!undone.can_undo());
            }
        }
    }

    #[test]
    fn a_selected_encoder_has_the_lock_of_the_value_it_turns() {
        let lock = |commands: &[Command], field| Lock::of(&document(TWO_PARTS, commands), field);
        assert_eq!(
            lock(&[], Field::Transpose),
            Some(Lock::Field(Field::Transpose))
        );
        // The first part's slide, whose time is its envelope's attack.
        let slide = [Command::SelectMod(1)];
        assert_eq!(lock(&slide, Field::ModAttack), Some(Lock::PitchTime));
        assert_eq!(lock(&slide, Field::ModDecay), None);
        for kept in [Field::Freq, Field::Volume, Field::Cutoff, Field::Detune] {
            assert_eq!(lock(&[], kept), None, "{kept:?}");
        }
        // The second part's modulators, by the selected slot.
        let on = |slot| [Command::SelectPart(1), Command::SelectMod(slot)];
        let sustain = Field::ModSustain;
        assert_eq!(lock(&on(0), sustain), Some(Lock::Level(sustain)));
        assert_eq!(lock(&on(0), Field::ModAmount), None);
        assert_eq!(lock(&on(2), Field::ModAmount), Some(Lock::PitchAmount));
        assert_eq!(lock(&on(2), Field::ModDecay), Some(Lock::PitchTime));
        assert_eq!(lock(&on(2), Field::ModAttack), None);
        for other in [1, 3] {
            assert_eq!(lock(&on(other), Field::ModAmount), None);
            assert_eq!(lock(&on(other), Field::ModDecay), None);
        }
    }
}

//! Audio-thread callback mixer for synthesized sound. A `'static` processor
//! attached to raylib's master mix via `AttachAudioMixedProcessor` owns a
//! fixed voice array and sums them into the output buffer on the audio thread.
//!
//! The game thread only posts events (note-on/off, set-param, stop-all) through
//! a lock-free SPSC ring; the callback drains the ring per buffer, then renders.
//!
//! The mixer also plays patterns: it owns each playing pattern's clock and
//! ticks it once per output sample, so a step's notes start on the exact
//! sample the step does, and patterns keep time while the game's frames
//! stall (ADR 0017). The pattern registry drives them with pattern events and
//! reads back each one's step and end from atomics published here.
//!
//! Threading: one producer (game thread, `engine().post`), one consumer (audio
//! thread, [`mix`]). The voice array is touched only by the consumer, so it
//! needs no locks. The `unsafe` rests on that invariant.
//!
//! A voice plays a waveform or a Plaits model (`crate::plaits`). A model
//! renders through its voice slot's part renderer, whose work buffer is too
//! big for the engine `static`: [`attach`] allocates them all once, before
//! the mixer starts. The voice then runs the model's output through its
//! part's tone (aux crossfade, low-pass gate, filter, amp), which is small
//! and lives in the voice.
//!
//! [`mix`] does no alloc, takes no locks, never panics: fixed ring + voice
//! array + part renderers, f32 math, soft-clip. A post to a full ring is
//! dropped, never blocks.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::modulator::{Envelope, ModShape};
use crate::pattern::Pattern;
use crate::pattern_player::{Action, PatternPlayer};
use crate::plaits::{
    Controls, DEFAULT_ACCENT, FilterType, GateSettings, Model, ModelSettings, PartRenderer,
    PartTone, ToneSettings, hz_to_note,
};
use crate::synth::{LoopOsc, SAMPLE_RATE, SynthSpec};

/// Bus tag for routing voices to different volume sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Sfx,
    Music,
}

/// Maximum simultaneous synth voices. Beyond this the mixer steals the
/// quietest voice. 16 is generous for chiptune-style sfx without making the
/// per-frame voice sweep costly.
pub const MAX_VOICES: usize = 16;

/// Patterns the mixer can play at once, each in its own slot. Playing
/// another fails rather than stopping one (ADR 0017).
pub const MAX_PATTERNS: usize = 8;

/// Game -> audio event ring capacity. Power of two for the wrap mask; 256
/// absorbs bursts (e.g. a chord) with margin.
const RING_CAP: usize = 256;
const RING_MASK: usize = RING_CAP - 1;

/// How long a live volume change (`SetParam`) takes to reach its target:
/// long enough not to click, short enough to sound immediate.
const VOLUME_RAMP_MS: f32 = 5.0;
const VOLUME_RAMP_SAMPLES: u32 = (VOLUME_RAMP_MS * SAMPLE_RATE as f32 / 1000.0) as u32;

/// Envelope parameters (attack, hold, decay, sustain, release).
#[derive(Debug, Clone, Copy)]
pub struct EnvSpec {
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
}

impl EnvSpec {
    /// Default AHD shape: attack 4ms, hold 0ms, decay 120ms (percussive blip),
    /// sustain 1.0, release 30ms.
    pub fn default_ahd() -> Self {
        Self {
            attack_ms: 4.0,
            hold_ms: 0.0,
            decay_ms: 120.0,
            sustain: 1.0,
            release_ms: 30.0,
        }
    }
}

/// Synth options from the Lua API, each field optional; resolved into a Patch.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PatchOpts {
    pub wave: Option<i32>,
    pub freq_hz: Option<f32>,
    pub volume: Option<f32>,
    pub param: Option<f32>,
    pub shape: Option<i32>,
    pub attack_ms: Option<f32>,
    pub hold_ms: Option<f32>,
    pub decay_ms: Option<f32>,
    pub sustain: Option<f32>,
    pub release_ms: Option<f32>,
    pub slide_semitones: Option<f32>,
    pub slide_ms: Option<f32>,
    /// A Plaits model (`synth.VA`), played instead of `wave`; always a
    /// known model's number (the reader rejects others).
    pub model: Option<i32>,
    pub harmonics: Option<f32>,
    pub timbre: Option<f32>,
    pub morph: Option<f32>,
    /// The part's filter type (`synth.LOWPASS`, ...); always a known
    /// type's number (the reader rejects others).
    pub filter: Option<i32>,
    pub cutoff: Option<f32>,
    pub resonance: Option<f32>,
    pub amp: Option<f32>,
    pub aux: Option<f32>,
    /// Whether the part's low-pass gate is on, with its decay and colour
    /// (`gate_color` in Lua, as the API spells it).
    pub low_pass_gate: Option<bool>,
    pub gate_decay: Option<f32>,
    pub gate_colour: Option<f32>,
}

impl PatchOpts {
    /// Reads a `synth.*` options table into a `PatchOpts`. The one reader for
    /// `synth.sfx`, `synth.music`, `pattern.compile` patches and the tools
    /// window, so a patch means the same thing everywhere. Missing keys stay
    /// `None`; a value of the wrong type, or a `model` or `filter` that
    /// names no model or filter type, is an error.
    pub fn from_lua_table(opts: &mlua::Table) -> mlua::Result<Self> {
        let model = opts.get::<Option<i32>>("model")?;
        if let Some(m) = model
            && Model::from_i32(m).is_none()
        {
            return Err(mlua::Error::runtime(format!(
                "unknown synth model {m}: use a model constant such as synth.VA"
            )));
        }
        let filter = opts.get::<Option<i32>>("filter")?;
        if let Some(f) = filter
            && FilterType::from_i32(f).is_none()
        {
            return Err(mlua::Error::runtime(format!(
                "unknown synth filter {f}: use a filter constant such as synth.LOWPASS"
            )));
        }
        Ok(Self {
            filter,
            cutoff: opts.get::<Option<f32>>("cutoff")?,
            resonance: opts.get::<Option<f32>>("resonance")?,
            amp: opts.get::<Option<f32>>("amp")?,
            aux: opts.get::<Option<f32>>("aux")?,
            low_pass_gate: opts.get::<Option<bool>>("low_pass_gate")?,
            gate_decay: opts.get::<Option<f32>>("gate_decay")?,
            gate_colour: opts.get::<Option<f32>>("gate_color")?,
            model,
            harmonics: opts.get::<Option<f32>>("harmonics")?,
            timbre: opts.get::<Option<f32>>("timbre")?,
            morph: opts.get::<Option<f32>>("morph")?,
            wave: opts.get::<Option<i32>>("wave")?,
            freq_hz: opts.get::<Option<f32>>("freq")?,
            volume: opts.get::<Option<f32>>("volume")?,
            param: opts.get::<Option<f32>>("param")?,
            shape: opts.get::<Option<i32>>("shape")?,
            attack_ms: opts.get::<Option<f32>>("attack")?,
            hold_ms: opts.get::<Option<f32>>("hold")?,
            decay_ms: opts.get::<Option<f32>>("decay")?,
            sustain: opts.get::<Option<f32>>("sustain")?,
            release_ms: opts.get::<Option<f32>>("release")?,
            slide_semitones: opts.get::<Option<f32>>("slide")?,
            slide_ms: opts.get::<Option<f32>>("slide_ms")?,
        })
    }

    /// Resolves a PatchOpts into a fully-defaulted Patch on `bus`. All
    /// unspecified fields use engine defaults; shape defaults to 0 (AHD);
    /// a model's controls default to 0.5; its tone defaults to open,
    /// ungated, full level on the main output; out-of-range values are
    /// clamped.
    pub fn resolve(self, id: u32, bus: Bus) -> Patch {
        let env_defaults = EnvSpec::default_ahd();
        let env = EnvSpec {
            attack_ms: self.attack_ms.unwrap_or(env_defaults.attack_ms),
            hold_ms: self.hold_ms.unwrap_or(env_defaults.hold_ms),
            decay_ms: self.decay_ms.unwrap_or(env_defaults.decay_ms),
            sustain: self.sustain.unwrap_or(env_defaults.sustain),
            release_ms: self.release_ms.unwrap_or(env_defaults.release_ms),
        };

        let slide_semitones = self.slide_semitones.unwrap_or(0.0);
        let decay_ms_resolved = env.decay_ms;
        let slide_ms = self.slide_ms.unwrap_or(decay_ms_resolved);

        let wave_resolved = self.wave.unwrap_or(0);
        let freq_hz_resolved = self.freq_hz.unwrap_or(440.0);
        let volume_resolved = self.volume.unwrap_or(1.0);
        let param_resolved = self.param.unwrap_or(0.5);
        let shape_resolved = ModShape::from_i32(self.shape.unwrap_or(0));

        Patch {
            id,
            owner: 0,
            spec: crate::synth::SynthSpec::new(
                wave_resolved,
                freq_hz_resolved.round() as i32,
                0,
                param_resolved,
            ),
            freq_hz: freq_hz_resolved,
            volume: volume_resolved,
            shape: shape_resolved,
            env,
            slide_semitones,
            slide_ms,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            model: self
                .model
                .and_then(Model::from_i32)
                .map(|model| ModelSettings {
                    model,
                    harmonics: control(self.harmonics),
                    timbre: control(self.timbre),
                    morph: control(self.morph),
                }),
            tone: ToneSettings {
                filter: self.filter.and_then(FilterType::from_i32),
                cutoff: unit(self.cutoff, 1.0),
                resonance: unit(self.resonance, 0.0),
                amp: unit(self.amp, 1.0),
                aux: unit(self.aux, 0.0),
                low_pass_gate: self.low_pass_gate.unwrap_or(false).then(|| GateSettings {
                    decay: unit(self.gate_decay, 0.5),
                    colour: unit(self.gate_colour, 0.5),
                }),
            },
            bus,
        }
    }
}

/// A model control as a patch sets it: `0.5` when unset, clamped to
/// `0.0..=1.0` (a NaN reads as unset).
fn control(v: Option<f32>) -> f32 {
    unit(v, 0.5)
}

/// A `0.0..=1.0` control: `default` when unset, else clamped (a NaN reads
/// as unset).
fn unit(v: Option<f32>, default: f32) -> f32 {
    v.filter(|v| !v.is_nan()).unwrap_or(default).clamp(0.0, 1.0)
}

/// A resolved note-on, `Copy` so it crosses the ring without allocation.
/// `id` ties a later note-off / set-param back to this voice.
#[derive(Debug, Clone, Copy)]
pub struct Patch {
    pub id: u32,
    /// Owning pattern id, so the sequencer can stop only its own voices.
    pub owner: u64,
    pub spec: SynthSpec,
    /// Base frequency in Hz; the slide bends around it, set-param retargets it.
    pub freq_hz: f32,
    /// Amplitude `0.0..=1.0`, applied on top of the envelope.
    pub volume: f32,
    pub shape: ModShape,
    pub env: EnvSpec,
    /// Pitch bend in semitones, reached over `slide_ms` from note-on then held
    /// (+up/-down, 0 = none). Evaluated per-sample. The arcade jump/coin knob.
    pub slide_semitones: f32,
    /// Slide window in ms; defaults to decay_ms if not specified.
    pub slide_ms: f32,
    /// Glide start, in semitones from `freq_hz`: the voice starts this far
    /// away and ramps to its own pitch over `glide_ms` (a pattern's step
    /// slide, ADR 0016). Adds to the bend. `0` means no glide.
    pub glide_from_semitones: f32,
    /// Glide window in ms.
    pub glide_ms: f32,
    /// The Plaits model the voice plays instead of `spec`'s waveform, if
    /// any. Pitch, envelope, slide, glide and volume apply to it alike.
    pub model: Option<ModelSettings>,
    /// The model's filter, amp, aux crossfade and low-pass gate; a
    /// waveform voice ignores it.
    pub tone: ToneSettings,
    /// Which master volume bus this voice rides (Sfx / Music slider).
    pub bus: Bus,
}

/// An event from the game thread to the audio thread.
#[derive(Debug, Clone, Copy)]
pub enum Event {
    /// Start (or retrigger) the voice identified by `Patch::id`.
    NoteOn(Patch),
    /// Drop the gate on this voice (-> release). No-op if no live match.
    NoteOff { id: u32 },
    /// Drop the gate on every voice owned by this sequence. A no-op if no
    /// live voice matches.
    StopOwner { owner: u64 },
    /// Live-update fields of the voice with this id; `None` fields are left
    /// unchanged. `freq_hz` glides click-free (phase is continuous);
    /// `volume` ramps over ~5 ms (ADR 0018); a non-finite one is ignored.
    /// A no-op if no live voice matches. Envelope/waveform are not
    /// retargetable mid-voice (the envelope is a running state machine),
    /// so they stay baked at note-on. Note: `freq_hz` is the
    /// voice's *base* frequency, which any active pitch `slide` bends around
    /// — retuning a still-sliding voice rebases the bend. In practice slide
    /// is used on fire-and-forget one-shots and `set_freq` on un-slid
    /// sustained voices, so the two don't overlap.
    SetParam {
        id: u32,
        freq_hz: Option<f32>,
        volume: Option<f32>,
    },
    /// Legato glide: move a held voice from its current pitch to `freq_hz`
    /// over `glide_ms`, without a new attack (a pattern's sliding tie, ADR
    /// 0016). Any bend carries on around the new pitch. A no-op if no live
    /// voice matches.
    Glide {
        id: u32,
        freq_hz: f32,
        glide_ms: f32,
    },
    /// Release every voice (e.g. on stop / scene change).
    StopAll,
    /// Start playing a pattern in mixer slot `slot`. The mixer uses both
    /// pointers until a stop or the pattern's end lets go of them; the
    /// pattern registry owns them and frees them once the mixer has.
    PatternStart {
        slot: usize,
        player: *mut PatternPlayer,
        pattern: *const Pattern,
    },
    /// Stop pattern `id` in `slot` and release its voices.
    PatternStop { slot: usize, id: u64 },
    /// Pause or resume pattern `id` in `slot`.
    PatternPause { slot: usize, id: u64, paused: bool },
    /// Move pattern `id` in `slot` to the start of `step`.
    #[cfg(desktop)]
    PatternSeek { slot: usize, id: u64, step: usize },
    /// Swap the steps and patches pattern `id` in `slot` plays for
    /// `pattern`, keeping its clock and voices: the next step plays it.
    #[cfg(desktop)]
    PatternSwap {
        slot: usize,
        id: u64,
        pattern: *const Pattern,
    },
}

/// One audio-thread-owned voice. Inactive voices are free to claim.
struct Voice {
    active: bool,
    id: u32,
    owner: u64,
    osc: LoopOsc,
    /// The model the voice plays instead of `osc`, rendered by the voice
    /// slot's [`PartRenderer`].
    model: Option<ModelSettings>,
    /// Whether the slot's renderer still has to start `model`: set by a
    /// note-on, cleared by the first sample.
    model_pending: bool,
    /// What the part does to the model's sound: filter, amp, aux
    /// crossfade, low-pass gate.
    tone: PartTone,
    /// Amplitude envelope; drives the voice's gain and its lifetime.
    amp: Envelope,
    /// Pitch envelope: a ramp-and-hold whose `0..1` output scales
    /// `slide_semitones` into a per-sample bend. `0` depth means no bend.
    pitch: Envelope,
    /// Base (un-slid) frequency; the slide bends around it, set-param retargets.
    freq_hz: f32,
    /// Pitch slide depth in semitones (see [`Patch::slide_semitones`]); `0`
    /// when the patch requested no slide.
    slide_semitones: f32,
    /// Glide contour: a ramp-and-hold whose `0..1` output fades
    /// `glide_from_semitones` out to zero.
    glide: Envelope,
    /// Where the glide starts, in semitones from `freq_hz`; `0` = no glide.
    glide_from_semitones: f32,
    /// The volume the voice is playing at now; a set-param ramps it.
    volume: f32,
    /// Where a set-param volume ramp is heading.
    volume_target: f32,
    /// How much the ramp moves `volume` each sample.
    volume_step: f32,
    /// Samples left in the volume ramp; `0` = not ramping.
    volume_ramp_left: u32,
    /// Which master volume bus scales this voice (Sfx / Music slider).
    bus: Bus,
    /// Note still held. Note-off clears it (-> release); AHD/DRUM self-terminate.
    gate: bool,
    /// Monotonic claim order, for oldest-voice tie-break when stealing.
    seq: u64,
}

impl Voice {
    const fn silent() -> Self {
        Self {
            active: false,
            id: 0,
            owner: 0,
            osc: LoopOsc::silent(),
            model: None,
            model_pending: false,
            tone: PartTone::silent(),
            amp: Envelope::silent(),
            pitch: Envelope::silent(),
            freq_hz: 0.0,
            slide_semitones: 0.0,
            glide: Envelope::silent(),
            glide_from_semitones: 0.0,
            volume: 0.0,
            volume_target: 0.0,
            volume_step: 0.0,
            volume_ramp_left: 0,
            bus: Bus::Sfx,
            gate: false,
            seq: 0,
        }
    }

    /// Builds a live voice from a note-on patch. `pattern` is the engine's claim
    /// counter, for the oldest-voice steal tie-break. Owns the ms→samples
    /// slide conversion and the volume clamp.
    fn from_patch(p: &Patch, seq: u64) -> Self {
        // The slide is off unless both a window and a depth were requested;
        // zero the depth so `next_sample` skips the bend entirely.
        let has_slide = p.slide_ms > 0.0 && p.slide_semitones != 0.0;
        Self {
            active: true,
            id: p.id,
            owner: p.owner,
            osc: LoopOsc::new(&p.spec),
            model: p.model,
            model_pending: p.model.is_some(),
            tone: PartTone::start(p.tone),
            amp: Envelope::new(
                p.shape,
                p.env.attack_ms,
                p.env.hold_ms,
                p.env.decay_ms,
                p.env.sustain,
                p.env.release_ms,
            ),
            pitch: Envelope::ramp_hold(p.slide_ms),
            freq_hz: p.freq_hz,
            slide_semitones: if has_slide { p.slide_semitones } else { 0.0 },
            glide: Envelope::ramp_hold(p.glide_ms),
            glide_from_semitones: if p.glide_ms > 0.0 {
                p.glide_from_semitones
            } else {
                0.0
            },
            volume: p.volume.clamp(0.0, 1.0),
            volume_target: p.volume.clamp(0.0, 1.0),
            volume_step: 0.0,
            volume_ramp_left: 0,
            bus: p.bus,
            gate: true,
            seq,
        }
    }

    /// Renders the next enveloped, volume-scaled sample and advances the
    /// voice. A model voice plays through `part`, its slot's renderer
    /// (silent without one). Self-clears `active` once the envelope
    /// finishes, so the mixer never touches voice internals. Audio-thread
    /// only.
    fn next_sample(&mut self, part: Option<&mut PartRenderer>) -> f32 {
        let g = self.amp.tick(self.gate);
        // Pitch envelope (ticked ungated: the bend holds through note-off)
        // ramps `0..1`; scaled by depth it's the live semitone offset. Linear
        // in semitones = exponential in Hz = a steady glide.
        let mut semis = 0.0;
        if self.slide_semitones != 0.0 {
            semis += self.slide_semitones * self.pitch.tick(true);
        }
        if self.glide_from_semitones != 0.0 {
            semis += self.glide_from_semitones * (1.0 - self.glide.tick(true));
        }
        let raw = match (self.model, part) {
            (None, _) => {
                let eff_freq = if semis != 0.0 {
                    self.freq_hz * 2.0f32.powf(semis / 12.0)
                } else {
                    self.freq_hz
                };
                self.osc.next_sample(eff_freq)
            }
            (Some(m), Some(part)) => {
                if self.model_pending {
                    part.start(m.model);
                    self.model_pending = false;
                }
                // Plaits takes pitch in semitones, so the bend adds on.
                let freq_hz = self.freq_hz;
                let (out, aux) = part.next_sample(self.gate, || Controls {
                    note: hz_to_note(freq_hz) + semis,
                    harmonics: m.harmonics,
                    timbre: m.timbre,
                    morph: m.morph,
                    accent: DEFAULT_ACCENT,
                });
                self.tone
                    .next_sample(out, aux, || hz_to_note(freq_hz) + semis)
            }
            (Some(_), None) => 0.0,
        };
        let s = raw * g * self.volume;
        if self.volume_ramp_left > 0 {
            self.volume_ramp_left -= 1;
            self.volume = if self.volume_ramp_left == 0 {
                self.volume_target
            } else {
                self.volume + self.volume_step
            };
        }
        if self.amp.is_done() {
            self.active = false;
        }
        s
    }

    /// Live-updates a sounding voice; `None` fields stay put. A new volume
    /// ramps in linearly over [`VOLUME_RAMP_MS`] from wherever the volume
    /// is now (mid-ramp included), so the change doesn't click. The ramp
    /// scales the output alongside the envelope, never through it.
    fn set_param(&mut self, freq_hz: Option<f32>, volume: Option<f32>) {
        if let Some(f) = freq_hz {
            self.freq_hz = f;
        }
        // A NaN volume would poison the mix until the voice ends.
        if let Some(v) = volume.filter(|v| v.is_finite()) {
            let target = v.clamp(0.0, 1.0);
            self.volume_target = target;
            self.volume_ramp_left = VOLUME_RAMP_SAMPLES;
            self.volume_step = (target - self.volume) / VOLUME_RAMP_SAMPLES as f32;
        }
    }

    /// Starts a legato glide from wherever the pitch is now (mid-glide
    /// included) to `freq_hz`. The envelope keeps running: no new attack.
    fn glide_to(&mut self, freq_hz: f32, glide_ms: f32) {
        let now = if self.glide_from_semitones != 0.0 {
            self.glide_from_semitones * (1.0 - self.glide.current_gain())
        } else {
            0.0
        };
        let from = now + 12.0 * (self.freq_hz / freq_hz).log2();
        self.freq_hz = freq_hz;
        self.glide = Envelope::ramp_hold(glide_ms);
        self.glide_from_semitones = if glide_ms > 0.0 && from.is_finite() {
            from
        } else {
            0.0
        };
    }

    /// Drops the gate, sending the envelope into release.
    fn release(&mut self) {
        self.gate = false;
    }

    /// Steal priority: the current envelope gain (quietest voice is stolen
    /// first). Volume is excluded so a held-but-turned-down voice isn't
    /// preferentially evicted.
    fn steal_score(&self) -> f32 {
        self.amp.current_gain()
    }
}

/// Lock-free SPSC ring of [`Event`]s. One producer (game thread), one
/// consumer (audio thread). `head` is the consumer cursor, `tail` the
/// producer cursor; both increase monotonically and are masked into the
/// backing array. Full when `tail - head == RING_CAP`.
struct EventRing {
    buf: [UnsafeCell<Event>; RING_CAP],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl EventRing {
    const fn new() -> Self {
        Self {
            buf: [const { UnsafeCell::new(Event::StopAll) }; RING_CAP],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Producer side. Returns `false` (dropping the event) if the ring is full.
    ///
    /// # Safety
    /// Must be called from the single producer thread only.
    #[cfg(test)]
    unsafe fn push(&self, ev: Event) -> bool {
        unsafe { self.push_counted(ev) }.is_some()
    }

    /// Producer side. Returns the event's sequence number (its position in
    /// the never-wrapping count of events), or `None` (dropping the event)
    /// if the ring is full.
    ///
    /// # Safety
    /// Must be called from the single producer thread only.
    unsafe fn push_counted(&self, ev: Event) -> Option<usize> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= RING_CAP {
            return None; // full
        }
        // SAFETY: this slot is owned by the producer until the release
        // store below publishes it; the consumer won't read past `tail`.
        unsafe { *self.buf[tail & RING_MASK].get() = ev };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(tail)
    }

    /// Consumer side. Returns the next event, or `None` if empty.
    ///
    /// # Safety
    /// Must be called from the single consumer thread only.
    unsafe fn pop(&self) -> Option<Event> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None; // empty
        }
        // SAFETY: `head < tail` so this slot was published by a release
        // store in `push`; we read it before advancing `head`.
        let ev = unsafe { *self.buf[head & RING_MASK].get() };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(ev)
    }
}

/// A mixer slot for one playing pattern. Both pointers are null when free.
#[derive(Clone, Copy)]
struct PatternSlot {
    player: *mut PatternPlayer,
    pattern: *const Pattern,
}

impl PatternSlot {
    const FREE: Self = Self {
        player: std::ptr::null_mut(),
        pattern: std::ptr::null(),
    };

    /// The player in this slot, if it plays pattern `id`.
    ///
    /// # Safety
    /// Audio thread only; the pointers are live while the slot holds them.
    unsafe fn player(&mut self, id: u64) -> Option<&mut PatternPlayer> {
        // SAFETY: a non-null player stays valid until this slot lets go.
        let player = unsafe { self.player.as_mut()? };
        (player.id() == id).then_some(player)
    }
}

/// Packs a pattern's id and step into one atomic word, so a reader never
/// pairs one pattern's id with another's step.
fn pack_step(id: u64, step: usize) -> u64 {
    (id << 24) | (step.min(0xFF_FFFF) as u64)
}

/// The engine: event ring, voice array and pattern slots. A single
/// `'static` instance ([`engine`]) backs the master processor, since the
/// callback gets no user pointer.
pub struct AudioEngine {
    ring: EventRing,
    /// Audio-thread-only; `UnsafeCell` since the callback mutates it through a
    /// shared `&'static`. Sound because only the audio thread touches it.
    voices: UnsafeCell<[Voice; MAX_VOICES]>,
    /// One [`PartRenderer`] per voice slot, for voices playing a model.
    /// About 16 KB each, so they live on the heap rather than in the
    /// engine (a `static`): [`install_part_renderers`] allocates them once,
    /// before the mixer first runs, and the mixer reuses them for every
    /// note. Audio-thread-only after that.
    ///
    /// [`install_part_renderers`]: AudioEngine::install_part_renderers
    parts: UnsafeCell<Option<Box<[PartRenderer]>>>,
    /// Voice claim order (audio-thread-only).
    seq: UnsafeCell<u64>,
    /// The playing patterns (audio-thread-only).
    patterns: UnsafeCell<[PatternSlot; MAX_PATTERNS]>,
    /// Per slot, the playing pattern's id and current step, packed by
    /// [`pack_step`]. Written audio, read game.
    pattern_steps: [AtomicU64; MAX_PATTERNS],
    /// Per slot, the id of a one-shot pattern that finished there, until
    /// the game thread takes it; 0 for none. Written audio, read game.
    pattern_ended: [AtomicU64; MAX_PATTERNS],
    /// While true, every pattern's clock stands still (the pause menu, the
    /// app in the background). Written by any thread, read audio.
    patterns_paused: AtomicBool,
    /// How many ring events the mixer has applied, counted like the ring's
    /// cursors. Once it passes an event's sequence number the mixer is done
    /// with whatever that event let go of. Written audio, read game.
    applied: AtomicUsize,
    /// SFX bus volume (pause-menu sfx level) as f32 bits. Read on the
    /// audio thread, written on the game thread — an atomic so the two don't
    /// tear. Applied on top of each sfx-bus voice's own volume in
    /// [`render`](AudioEngine::render).
    sfx_vol_bits: AtomicU32,
    /// Music bus volume (pause-menu music level) as f32 bits. Read on the
    /// audio thread, written on the game thread — an atomic so the two don't
    /// tear. Applied on top of each music-bus voice's own volume in
    /// [`render`](AudioEngine::render).
    music_vol_bits: AtomicU32,
    /// Source of unique voice ids handed to the game thread by
    /// [`next_id`](AudioEngine::next_id), so a one-shot can still be stopped
    /// early and two concurrent voices never collide.
    next_id: AtomicU32,
    /// Set once the processor is attached, to avoid double-attach.
    attached: AtomicBool,
    /// While true, [`render`](AudioEngine::render) emits silence and
    /// freezes voice state, so a sustained voice resumes where it left
    /// off. Written game, read audio.
    paused: AtomicBool,
}

// SAFETY: the ring is a correct SPSC structure; `voices`, `seq` and
// `patterns` are touched only by the audio thread. The pattern pointers an
// event carries are owned by the game thread, which frees them only after
// [`AudioEngine::has_applied`] says the mixer let go. See the module-level
// threading model.
unsafe impl Sync for AudioEngine {}

impl AudioEngine {
    const fn new() -> Self {
        Self {
            ring: EventRing::new(),
            voices: UnsafeCell::new([const { Voice::silent() }; MAX_VOICES]),
            parts: UnsafeCell::new(None),
            seq: UnsafeCell::new(0),
            patterns: UnsafeCell::new([PatternSlot::FREE; MAX_PATTERNS]),
            pattern_steps: [const { AtomicU64::new(0) }; MAX_PATTERNS],
            pattern_ended: [const { AtomicU64::new(0) }; MAX_PATTERNS],
            patterns_paused: AtomicBool::new(false),
            applied: AtomicUsize::new(0),
            sfx_vol_bits: AtomicU32::new(0x3f80_0000), // 1.0_f32 bits
            music_vol_bits: AtomicU32::new(0x3f80_0000), // 1.0_f32 bits
            next_id: AtomicU32::new(1),
            attached: AtomicBool::new(false),
            paused: AtomicBool::new(false),
        }
    }

    /// Allocates the voices' part renderers, once; later calls do nothing.
    ///
    /// # Safety
    /// The mixer must not be running yet: no [`render`](Self::render) may
    /// run concurrently. [`attach`] calls it before attaching the mixer.
    unsafe fn install_part_renderers(&self) {
        // SAFETY: no render runs concurrently (the caller's contract).
        let parts = unsafe { &mut *self.parts.get() };
        if parts.is_none() {
            *parts = Some((0..MAX_VOICES).map(|_| PartRenderer::new()).collect());
        }
    }

    /// Pauses/resumes synth output; while paused, voice state is frozen.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    /// Stops or restarts every pattern's clock. Safe from any thread.
    pub fn set_patterns_paused(&self, paused: bool) {
        self.patterns_paused.store(paused, Ordering::Relaxed);
    }

    /// Posts an event from the game thread. Returns `false` if the ring was
    /// full and the event dropped. Lock-free; safe to call every frame.
    pub fn post(&self, ev: Event) -> bool {
        self.post_counted(ev).is_some()
    }

    /// Posts an event and returns its sequence number, for
    /// [`has_applied`](Self::has_applied); `None` if the ring was full.
    pub fn post_counted(&self, ev: Event) -> Option<usize> {
        // SAFETY: nekomata posts from a single thread (the game loop).
        unsafe { self.ring.push_counted(ev) }
    }

    /// Whether the mixer has applied the event numbered `seq`.
    pub fn has_applied(&self, seq: usize) -> bool {
        let applied = self.applied.load(Ordering::Acquire);
        (applied.wrapping_sub(seq) as isize) > 0
    }

    /// The step pattern `id` in `slot` last started, once the mixer has it.
    pub fn pattern_step(&self, slot: usize, id: u64) -> Option<usize> {
        let packed = self.pattern_steps.get(slot)?.load(Ordering::Acquire);
        (packed >> 24 == id).then_some((packed & 0xFF_FFFF) as usize)
    }

    /// Takes the id of a one-shot pattern that finished in `slot`. The
    /// mixer has let go of it.
    pub fn take_pattern_ended(&self, slot: usize) -> Option<u64> {
        let id = self.pattern_ended.get(slot)?.swap(0, Ordering::AcqRel);
        (id != 0).then_some(id)
    }

    /// Sets the SFX bus synth volume `0.0..=1.0` (pause-menu sfx level).
    /// Game-thread side; takes effect on the next audio buffer.
    pub fn set_sfx_volume(&self, v: f32) {
        self.sfx_vol_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Sets the music bus synth volume `0.0..=1.0` (pause-menu music level).
    /// Game-thread side; takes effect on the next audio buffer.
    pub fn set_music_volume(&self, v: f32) {
        self.music_vol_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Returns a fresh, never-reused voice id for the game thread.
    pub fn next_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Renders `frames` stereo frames, adding the synth mix into the
    /// interleaved f32 `buf` (`frames * 2` samples). Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn render(&self, buf: &mut [f32], frames: usize) {
        // SAFETY: consumer-thread-only access to the ring, voices and slots.
        let voices = unsafe { &mut *self.voices.get() };
        let mut parts = unsafe { (*self.parts.get()).as_deref_mut() };
        let seq = unsafe { &mut *self.seq.get() };
        let slots = unsafe { &mut *self.patterns.get() };
        while let Some(ev) = unsafe { self.ring.pop() } {
            unsafe { self.apply(voices, seq, slots, ev) };
            // Published after the event is applied: whatever it let go of
            // is no longer touched.
            let applied = self.applied.load(Ordering::Relaxed);
            self.applied
                .store(applied.wrapping_add(1), Ordering::Release);
        }

        // Paused: leave `buf` as-is (additive => silence) and freeze voices.
        if self.paused.load(Ordering::Relaxed) {
            return;
        }

        let sfx_vol = f32::from_bits(self.sfx_vol_bits.load(Ordering::Relaxed));
        let music_vol = f32::from_bits(self.music_vol_bits.load(Ordering::Relaxed));
        let patterns_run = !self.patterns_paused.load(Ordering::Relaxed)
            && slots.iter().any(|s| !s.player.is_null());
        // Defensive: never index past the buffer. By contract `buf` is
        // `frames * 2` stereo samples, but clamping keeps a mismatched
        // host buffer from panicking the audio thread (RT-safety).
        let frames = frames.min(buf.len() / 2);
        for frame in 0..frames {
            // Steps that start on this sample sound on it.
            if patterns_run {
                unsafe { self.tick_patterns(voices, seq, slots) };
            }
            let mut acc = 0.0f32;
            for (i, v) in voices.iter_mut().enumerate() {
                if v.active {
                    // Scale each voice by its bus volume before summing, so the
                    // Sfx and Music sliders attenuate the right voices.
                    let bus_vol = match v.bus {
                        Bus::Sfx => sfx_vol,
                        Bus::Music => music_vol,
                    };
                    let part = parts.as_deref_mut().and_then(|p| p.get_mut(i));
                    acc += v.next_sample(part) * bus_vol;
                }
            }
            // Soft-clip (tanh) so a dense chord can't blow past full-scale
            // and wrap. tanh has unit slope at 0, so quiet signals pass
            // through ~transparently; it only bends as the sum nears the
            // rail and asymptotes to +/-1 (still a hard bound). A plain
            // clamp instead flat-topped peaks, and with detuned voices the
            // clip engaged periodically -> an audible cycling buzz.
            let s = acc.tanh();
            buf[frame * 2] += s;
            buf[frame * 2 + 1] += s;
        }
    }

    /// Advances every playing pattern one sample, sounding the steps that
    /// start on it. A one-shot that finishes releases its voices and leaves
    /// its slot. Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn tick_patterns(
        &self,
        voices: &mut [Voice; MAX_VOICES],
        seq: &mut u64,
        slots: &mut [PatternSlot; MAX_PATTERNS],
    ) {
        for (i, slot) in slots.iter_mut().enumerate() {
            // SAFETY: a slot's pointers stay valid while it holds them.
            let Some(player) = (unsafe { slot.player.as_mut() }) else {
                continue;
            };
            let pattern = unsafe { &*slot.pattern };
            let id = player.id();
            let before = player.current_step();
            player.tick(pattern, &mut || self.next_id(), &mut |action| {
                apply_voice_event(voices, seq, action_event(action));
            });
            if player.current_step() != before {
                self.pattern_steps[i]
                    .store(pack_step(id, player.current_step()), Ordering::Release);
            }
            if player.is_finished() {
                apply_voice_event(voices, seq, Event::StopOwner { owner: id });
                *slot = PatternSlot::FREE;
                self.pattern_ended[i].store(id, Ordering::Release);
            }
        }
    }

    /// Applies one drained event. Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn apply(
        &self,
        voices: &mut [Voice; MAX_VOICES],
        seq: &mut u64,
        slots: &mut [PatternSlot; MAX_PATTERNS],
        ev: Event,
    ) {
        match ev {
            Event::PatternStart {
                slot,
                player,
                pattern,
            } => {
                if let Some(s) = slots.get_mut(slot) {
                    *s = PatternSlot { player, pattern };
                    // SAFETY: the registry hands over a live player.
                    let p = unsafe { &*player };
                    self.pattern_steps[slot]
                        .store(pack_step(p.id(), p.current_step()), Ordering::Release);
                }
            }
            Event::PatternStop { slot, id } => {
                if let Some(s) = slots.get_mut(slot)
                    && unsafe { s.player(id) }.is_some()
                {
                    *s = PatternSlot::FREE;
                    apply_voice_event(voices, seq, Event::StopOwner { owner: id });
                }
            }
            Event::PatternPause { slot, id, paused } => {
                if let Some(p) = slots.get_mut(slot).and_then(|s| unsafe { s.player(id) }) {
                    p.set_paused(paused);
                }
            }
            #[cfg(desktop)]
            Event::PatternSeek { slot, id, step } => {
                if let Some(p) = slots.get_mut(slot).and_then(|s| unsafe { s.player(id) }) {
                    p.seek(step);
                    self.pattern_steps[slot].store(pack_step(id, step), Ordering::Release);
                }
            }
            #[cfg(desktop)]
            Event::PatternSwap { slot, id, pattern } => {
                if let Some(s) = slots.get_mut(slot)
                    && unsafe { s.player(id) }.is_some()
                {
                    s.pattern = pattern;
                }
            }
            ev => apply_voice_event(voices, seq, ev),
        }
    }
}

/// The voice event a pattern's [`Action`] stands for.
fn action_event(action: Action) -> Event {
    match action {
        Action::NoteOn { note, voice } => {
            let mut patch = note.patch.resolve(voice, note.bus);
            // Tag the voice with its pattern so a stop or the pattern's end
            // releases it; resolve() leaves owner at 0.
            patch.owner = note.owner;
            if let Some(glide) = note.glide {
                patch.glide_from_semitones = glide.from_semitones;
                patch.glide_ms = glide.ms;
            }
            Event::NoteOn(patch)
        }
        Action::NoteOff { voice } => Event::NoteOff { id: voice },
        Action::Glide {
            voice,
            freq_hz,
            glide_ms,
        } => Event::Glide {
            id: voice,
            freq_hz,
            glide_ms,
        },
        Action::SetVolume { voice, volume } => Event::SetParam {
            id: voice,
            freq_hz: None,
            volume: Some(volume),
        },
    }
}

/// Applies a voice event (anything but a pattern event) to the voice array.
/// Audio-thread only.
fn apply_voice_event(voices: &mut [Voice; MAX_VOICES], seq: &mut u64, ev: Event) {
    match ev {
        Event::NoteOn(p) => {
            *seq = seq.wrapping_add(1);
            let slot = pick_slot(voices);
            voices[slot] = Voice::from_patch(&p, *seq);
        }
        Event::NoteOff { id } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.release();
                }
            }
        }
        Event::StopOwner { owner } => {
            for v in voices.iter_mut() {
                if v.active && v.owner == owner {
                    v.gate = false;
                }
            }
        }
        Event::SetParam {
            id,
            freq_hz,
            volume,
        } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.set_param(freq_hz, volume);
                }
            }
        }
        Event::Glide {
            id,
            freq_hz,
            glide_ms,
        } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.glide_to(freq_hz, glide_ms);
                }
            }
        }
        Event::StopAll => {
            for v in voices.iter_mut() {
                if v.active {
                    v.release();
                }
            }
        }
        // Pattern events are the engine's, handled in `apply`.
        _ => {}
    }
}

/// Picks a slot for a new note: first inactive slot, else the quietest active
/// voice (lowest envelope gain), tie-broken by oldest `pattern`.
fn pick_slot(voices: &[Voice; MAX_VOICES]) -> usize {
    if let Some(i) = voices.iter().position(|v| !v.active) {
        return i;
    }
    let mut best = 0;
    let mut best_gain = f32::INFINITY;
    let mut best_seq = u64::MAX;
    for (i, v) in voices.iter().enumerate() {
        let g = v.steal_score();
        if g < best_gain || (g == best_gain && v.seq < best_seq) {
            best = i;
            best_gain = g;
            best_seq = v.seq;
        }
    }
    best
}

/// The process-wide engine instance backing the master processor.
static ENGINE: AudioEngine = AudioEngine::new();

/// Accessor for the global engine (event posting from the game thread).
pub fn engine() -> &'static AudioEngine {
    &ENGINE
}

/// Serializes tests that drive the global [`ENGINE`]: it has one producer
/// and one consumer, and [`AudioEngine::active_owners`] renders on the
/// test's thread.
#[cfg(test)]
pub(crate) static ENGINE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
impl AudioEngine {
    /// Test-only: drains pending events (via a short render) and returns the
    /// `owner` of every currently-active voice. Lets a test assert that a
    /// dispatched voice carries its owning pattern id, so `StopOwner` can
    /// later release it.
    pub(crate) fn active_owners(&self) -> Vec<u64> {
        let mut buf = [0.0f32; 64];
        unsafe { self.render(&mut buf, 32) };
        let voices = unsafe { &*self.voices.get() };
        voices
            .iter()
            .filter(|v| v.active)
            .map(|v| v.owner)
            .collect()
    }

    /// Test-only: gives the voices their part renderers, as [`attach`]
    /// does, so model voices sound. Hold [`ENGINE_TEST_LOCK`] when calling
    /// it on the global engine.
    pub(crate) fn install_part_renderers_for_test(&self) {
        // SAFETY: tests render an engine only on the thread that holds it
        // (the global one under ENGINE_TEST_LOCK), so none renders now.
        unsafe { self.install_part_renderers() };
    }

    /// Test-only: renders `frames` frames as the audio thread would, and
    /// returns the mix.
    pub(crate) fn render_for_test(&self, frames: usize) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames * 2];
        unsafe { self.render(&mut buf, frames) };
        buf
    }

    /// Test-only: each active, still-gated voice's owner and base pitch.
    pub(crate) fn held_voices(&self) -> Vec<(u64, f32)> {
        let voices = unsafe { &*self.voices.get() };
        voices
            .iter()
            .filter(|v| v.active && v.gate)
            .map(|v| (v.owner, v.freq_hz))
            .collect()
    }
}

/// The master mixed processor. raylib invokes this on the audio thread with
/// the interleaved f32 stereo buffer (`frames * 2` samples); we add in place.
///
/// # Safety
/// Invoked by raylib on the audio thread only; `buffer` is valid for
/// `frames * 2` f32 samples for the duration of the call.
pub unsafe extern "C" fn mix(buffer: *mut std::ffi::c_void, frames: u32) {
    let buf = unsafe { std::slice::from_raw_parts_mut(buffer as *mut f32, frames as usize * 2) };
    // SAFETY: raylib calls this on the single audio thread (sole consumer).
    unsafe { ENGINE.render(buf, frames as usize) };
}

/// Attaches [`mix`] to the master mix, once. Idempotent.
///
/// # Safety
/// `audio` must outlive the attachment; detach before the device closes.
pub unsafe fn attach(audio: &sola_raylib::prelude::RaylibAudio) {
    if !ENGINE.attached.swap(true, Ordering::AcqRel) {
        // SAFETY: the mixer isn't attached yet, so it can't be running.
        unsafe { ENGINE.install_part_renderers() };
        unsafe { audio.attach_audio_mixed_processor(mix) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(id: u32, vol: f32) -> Patch {
        Patch {
            id,
            owner: 0,
            spec: SynthSpec::new(2, 440, 0, 0.5), // square; duration unused by the mixer
            freq_hz: 440.0,
            volume: vol,
            shape: ModShape::Adsr,
            env: EnvSpec {
                attack_ms: 1.0,
                hold_ms: 0.0,
                decay_ms: 1.0,
                sustain: 0.8,
                release_ms: 5.0,
            },
            slide_semitones: 0.0,
            slide_ms: 0.0,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            model: None,
            tone: ToneSettings::default(),
            bus: Bus::Sfx,
        }
    }

    /// Output frames in `ms` milliseconds.
    fn frames(ms: usize) -> usize {
        ms * SAMPLE_RATE as usize / 1000
    }

    // Build a fresh engine (not the global) so tests don't share state.
    fn fresh() -> AudioEngine {
        let e = AudioEngine::new();
        // SAFETY: nothing renders this engine yet.
        unsafe { e.install_part_renderers() };
        e
    }

    /// Counts this thread's heap allocations and frees, so a test can show
    /// the mixer makes none.
    mod alloc_counter {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNT: Cell<usize> = const { Cell::new(0) };
        }

        fn count() {
            let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        }

        struct Counting;

        // SAFETY: forwards every call to the system allocator.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                count();
                unsafe { System.alloc(layout) }
            }
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                count();
                unsafe { System.alloc_zeroed(layout) }
            }
            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
                count();
                unsafe { System.realloc(ptr, layout, size) }
            }
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                count();
                unsafe { System.dealloc(ptr, layout) }
            }
        }

        #[global_allocator]
        static COUNTING: Counting = Counting;

        /// Allocations and frees on this thread so far.
        pub fn heap_calls() -> usize {
            COUNT.with(|c| c.get())
        }
    }

    #[test]
    fn mixing_with_patterns_playing_neither_allocates_nor_frees() {
        use crate::pattern::{Step, StepParams, parse_note_token};
        use std::collections::BTreeMap;

        // Every kind of step: notes, a sliding note, a sliding tie, a rest.
        let note = |n| parse_note_token(n).unwrap();
        let slide = |n| match parse_note_token(n).unwrap() {
            Step::Pitch(f, _) => Step::Pitch(
                f,
                StepParams {
                    volume: Some(0.7),
                    slide: Some(true),
                },
            ),
            _ => unreachable!(),
        };
        let steps = vec![
            note("C4"),
            slide("E4"),
            Step::Tie {
                slide: true,
                volume: None,
            },
            note("G4"),
            Step::Rest,
        ];
        let mut tracks = BTreeMap::new();
        tracks.insert("lead".to_string(), steps);
        let mut patches = BTreeMap::new();
        let held = PatchOpts {
            wave: Some(0),
            freq_hz: None,
            volume: Some(0.5),
            param: None,
            shape: Some(1), // ADSR: held until released
            attack_ms: Some(1.0),
            hold_ms: None,
            decay_ms: Some(10.0),
            sustain: Some(0.8),
            release_ms: Some(5.0),
            slide_semitones: None,
            slide_ms: Some(20.0),
            ..Default::default()
        };
        patches.insert("lead".to_string(), held);
        // 480 bpm, 4 steps a beat: a step is about 1378 samples.
        let pattern = crate::pattern::compile_multi_track_pattern_with_steps(
            &tracks,
            480.0,
            4.0,
            &patches,
            true,
            Bus::Music,
        )
        .unwrap();
        let one_shot = Pattern {
            looping: false,
            ..pattern.clone()
        };

        let e = fresh();
        let mut buf = vec![0.0f32; 4096 * 2];
        let start = |slot: usize, id: u64, pattern: &Pattern| {
            let pattern = Box::into_raw(Box::new(pattern.clone()));
            let player = Box::into_raw(Box::new(PatternPlayer::new(id, unsafe { &*pattern }, 0)));
            e.post(Event::PatternStart {
                slot,
                player,
                pattern,
            });
        };
        start(0, 1, &pattern);
        start(1, 2, &one_shot);

        let before = alloc_counter::heap_calls();
        // About twelve steps: loop wraps, the one-shot ends, then a pause,
        // a seek and a stop.
        for _ in 0..4 {
            unsafe { e.render(&mut buf, 4096) };
        }
        e.post(Event::PatternPause {
            slot: 0,
            id: 1,
            paused: true,
        });
        unsafe { e.render(&mut buf, 256) };
        e.post(Event::PatternPause {
            slot: 0,
            id: 1,
            paused: false,
        });
        e.post(Event::PatternSeek {
            slot: 0,
            id: 1,
            step: 2,
        });
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::PatternStop { slot: 0, id: 1 });
        unsafe { e.render(&mut buf, 256) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
        assert_eq!(e.take_pattern_ended(1), Some(2), "the one-shot ran out");
        // The test leaks both patterns: the registry is what frees them.
    }

    #[test]
    fn patch_opts_reads_every_synth_option_from_a_lua_table() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load(
                "return { wave = 2, freq = 330, volume = 0.25, param = 0.1, shape = 1,
                   attack = 5, hold = 6, decay = 7, sustain = 0.4, release = 8,
                   slide = -12, slide_ms = 90 }",
            )
            .eval()
            .unwrap();
        let opts = PatchOpts::from_lua_table(&tbl).unwrap();
        assert_eq!(opts.wave, Some(2));
        assert_eq!(opts.freq_hz, Some(330.0));
        assert_eq!(opts.volume, Some(0.25));
        assert_eq!(opts.param, Some(0.1));
        assert_eq!(opts.shape, Some(1));
        assert_eq!(opts.attack_ms, Some(5.0));
        assert_eq!(opts.hold_ms, Some(6.0));
        assert_eq!(opts.decay_ms, Some(7.0));
        assert_eq!(opts.sustain, Some(0.4));
        assert_eq!(opts.release_ms, Some(8.0));
        assert_eq!(opts.slide_semitones, Some(-12.0));
        assert_eq!(opts.slide_ms, Some(90.0));
    }

    #[test]
    fn patch_opts_leaves_missing_lua_options_unset() {
        let lua = mlua::Lua::new();
        let tbl = lua.create_table().unwrap();
        let opts = PatchOpts::from_lua_table(&tbl).unwrap();
        assert_eq!(opts.wave, None);
        assert_eq!(opts.freq_hz, None);
        assert_eq!(opts.hold_ms, None);
        assert_eq!(opts.slide_ms, None);
    }

    #[test]
    fn patch_opts_rejects_a_non_numeric_lua_option() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load("return { freq = 'high' }").eval().unwrap();
        assert!(PatchOpts::from_lua_table(&tbl).is_err());
    }

    #[test]
    fn patch_opts_reads_a_model_and_its_controls() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load("return { model = 0, harmonics = 0.2, timbre = 0.7, morph = 0.3 }")
            .eval()
            .unwrap();
        let patch = PatchOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(1, Bus::Sfx);
        assert_eq!(
            patch.model,
            Some(ModelSettings {
                model: Model::Va,
                harmonics: 0.2,
                timbre: 0.7,
                morph: 0.3,
            })
        );
    }

    #[test]
    fn a_model_patch_defaults_and_clamps_its_controls() {
        let opts = PatchOpts {
            model: Some(0),
            harmonics: Some(-1.0),
            timbre: Some(4.0),
            morph: None,
            ..Default::default()
        };
        let m = opts.resolve(1, Bus::Sfx).model.unwrap();
        assert_eq!((m.harmonics, m.timbre, m.morph), (0.0, 1.0, 0.5));
        assert_eq!(PatchOpts::default().resolve(1, Bus::Sfx).model, None);
    }

    fn resolve_lua(src: &str) -> mlua::Result<Patch> {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load(src).eval()?;
        Ok(PatchOpts::from_lua_table(&tbl)?.resolve(1, Bus::Sfx))
    }

    #[test]
    fn patch_opts_reads_a_parts_tone_controls() {
        let patch = resolve_lua(
            "return { model = 0, filter = 1, cutoff = 0.3, resonance = 0.6, amp = 0.5,
               aux = 0.25, low_pass_gate = true, gate_decay = 0.7, gate_color = 0.2 }",
        )
        .unwrap();
        assert_eq!(
            patch.tone,
            ToneSettings {
                filter: Some(FilterType::HighPass),
                cutoff: 0.3,
                resonance: 0.6,
                amp: 0.5,
                aux: 0.25,
                low_pass_gate: Some(GateSettings {
                    decay: 0.7,
                    colour: 0.2,
                }),
            }
        );
    }

    #[test]
    fn a_parts_tone_controls_default_to_an_open_ungated_main_output() {
        let tone = resolve_lua("return { model = 0 }").unwrap().tone;
        assert_eq!(tone, ToneSettings::default());
        assert_eq!(
            (tone.filter, tone.amp, tone.aux, tone.low_pass_gate),
            (None, 1.0, 0.0, None)
        );
        let gate = resolve_lua("return { low_pass_gate = true }")
            .unwrap()
            .tone
            .low_pass_gate;
        assert_eq!(
            gate,
            Some(GateSettings {
                decay: 0.5,
                colour: 0.5,
            }),
            "a gate's decay and colour default to the middle"
        );
        let off = resolve_lua("return { low_pass_gate = false, gate_decay = 0.2 }").unwrap();
        assert_eq!(off.tone.low_pass_gate, None);
    }

    #[test]
    fn a_parts_tone_controls_clamp_to_their_range() {
        let tone = resolve_lua(
            "return { cutoff = 2, resonance = -1, amp = 3, aux = -0.5,
               low_pass_gate = true, gate_decay = 9, gate_color = -9 }",
        )
        .unwrap()
        .tone;
        assert_eq!(
            (tone.cutoff, tone.resonance, tone.amp, tone.aux),
            (1.0, 0.0, 1.0, 0.0)
        );
        assert_eq!(
            tone.low_pass_gate,
            Some(GateSettings {
                decay: 1.0,
                colour: 0.0,
            })
        );
    }

    #[test]
    fn patch_opts_rejects_an_unknown_filter_type() {
        let err = resolve_lua("return { filter = 9 }")
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown synth filter 9"), "{err}");
    }

    #[test]
    fn patch_opts_rejects_an_unknown_model() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load("return { model = 99 }").eval().unwrap();
        let err = PatchOpts::from_lua_table(&tbl).unwrap_err().to_string();
        assert!(err.contains("unknown synth model 99"), "{err}");
    }

    #[test]
    fn patch_resolve_applies_defaults() {
        let opts = PatchOpts {
            wave: None,    // defaults to 0
            freq_hz: None, // defaults to 440
            volume: None,  // defaults to 1.0
            param: None,   // defaults to 0.5
            shape: None,   // defaults to 0 (AHD)
            attack_ms: None,
            hold_ms: None,
            decay_ms: None,
            sustain: None,
            release_ms: None,
            slide_semitones: None,
            slide_ms: None,
            ..Default::default()
        };
        let p = opts.resolve(1, Bus::Sfx);

        assert_eq!(p.id, 1);
        assert_eq!(p.bus, Bus::Sfx);
        assert_eq!(p.freq_hz, 440.0);
        assert_eq!(p.volume, 1.0);
        assert_eq!(p.shape, ModShape::Ahd);
        assert_eq!(p.env.attack_ms, 4.0);
        assert_eq!(p.env.hold_ms, 0.0);
        assert_eq!(p.env.decay_ms, 120.0);
        assert_eq!(p.env.sustain, 1.0);
        assert_eq!(p.env.release_ms, 30.0);
        assert_eq!(p.slide_semitones, 0.0);
        assert_eq!(p.slide_ms, 120.0); // defaults to decay_ms
    }

    #[test]
    fn patch_resolve_overrides_defaults() {
        let opts = PatchOpts {
            wave: Some(2), // square
            freq_hz: Some(880.0),
            volume: Some(0.5),
            param: Some(0.3),
            shape: Some(1), // ADSR
            attack_ms: Some(10.0),
            hold_ms: Some(5.0),
            decay_ms: Some(200.0),
            sustain: Some(0.6),
            release_ms: Some(50.0),
            slide_semitones: Some(12.0),
            slide_ms: Some(150.0),
            ..Default::default()
        };
        let p = opts.resolve(2, Bus::Music);

        assert_eq!(p.bus, Bus::Music); // bus propagates from the entry point
        assert_eq!(p.env.attack_ms, 10.0);
        assert_eq!(p.env.hold_ms, 5.0);
        assert_eq!(p.env.decay_ms, 200.0);
        assert_eq!(p.env.sustain, 0.6);
        assert_eq!(p.env.release_ms, 50.0);
        assert_eq!(p.slide_semitones, 12.0);
        assert_eq!(p.slide_ms, 150.0);
    }

    #[test]
    fn patch_resolve_slide_ms_defaults_to_decay() {
        let opts = PatchOpts {
            wave: None,
            freq_hz: None,
            volume: None,
            param: None,
            shape: None,
            attack_ms: None,
            hold_ms: None,
            decay_ms: Some(250.0),
            sustain: None,
            release_ms: None,
            slide_semitones: Some(5.0),
            slide_ms: None, // not specified
            ..Default::default()
        };
        let p = opts.resolve(3, Bus::Sfx);

        assert_eq!(p.env.decay_ms, 250.0);
        assert_eq!(p.slide_ms, 250.0); // should default to decay
    }

    #[test]
    fn ring_push_pop_fifo_order() {
        let e = fresh();
        unsafe {
            assert!(e.ring.push(Event::NoteOff { id: 1 }));
            assert!(e.ring.push(Event::NoteOff { id: 2 }));
            assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id: 1 })));
            assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id: 2 })));
            assert!(e.ring.pop().is_none());
        }
    }

    #[test]
    fn ring_drops_when_full_without_blocking() {
        let e = fresh();
        unsafe {
            for i in 0..RING_CAP {
                assert!(e.ring.push(Event::NoteOff { id: i as u32 }), "slot {i}");
            }
            // One past capacity is dropped, not blocked.
            assert!(!e.ring.push(Event::NoteOff { id: 999 }));
            // Draining one frees exactly one slot.
            assert!(e.ring.pop().is_some());
            assert!(e.ring.push(Event::NoteOff { id: 1000 }));
        }
    }

    #[test]
    fn ring_wraps_around_many_times() {
        let e = fresh();
        unsafe {
            // Push/pop far more than RING_CAP to exercise index wrap.
            for i in 0..RING_CAP * 4 {
                assert!(e.ring.push(Event::NoteOff { id: i as u32 }));
                assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id }) if id == i as u32));
            }
        }
    }

    #[test]
    fn note_on_claims_a_voice_and_renders_nonzero() {
        let e = fresh();
        assert!(e.post(Event::NoteOn(patch(1, 1.0))));
        let mut buf = vec![0.0f32; 64 * 2];
        unsafe { e.render(&mut buf, 64) };
        // A gated square at full volume produces signal.
        assert!(
            buf.iter().any(|&s| s.abs() > 0.01),
            "expected audible output"
        );
    }

    #[test]
    fn note_off_then_release_finishes_the_voice() {
        let e = fresh();
        e.post(Event::NoteOn(patch(7, 1.0)));
        let mut buf = vec![0.0f32; 32 * 2];
        unsafe { e.render(&mut buf, 32) }; // claim + start
        e.post(Event::NoteOff { id: 7 });
        // Release is 5ms (~220 samples); render well past it.
        let mut buf2 = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut buf2, 512) };
        // Voice should be reclaimed: a fresh note-on finds a free slot.
        let voices = unsafe { &*e.voices.get() };
        assert!(
            voices.iter().all(|v| !v.active),
            "all voices should be free"
        );
    }

    #[test]
    fn set_param_updates_a_live_voice_and_ignores_unknown_ids() {
        let e = fresh();
        e.post(Event::NoteOn(patch(5, 1.0)));
        let mut buf = vec![0.0f32; 8 * 2];
        unsafe { e.render(&mut buf, 8) }; // claim the voice
        e.post(Event::SetParam {
            id: 5,
            freq_hz: Some(880.0),
            volume: Some(0.25),
        });
        // Unknown id must not touch anything (and must not panic).
        e.post(Event::SetParam {
            id: 999,
            freq_hz: Some(110.0),
            volume: None,
        });
        // Drains the SetParam events and runs past the volume ramp.
        let mut long = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut long, 512) };
        let voices = unsafe { &*e.voices.get() };
        let v = voices.iter().find(|v| v.active && v.id == 5).unwrap();
        assert_eq!(v.freq_hz, 880.0);
        assert_eq!(v.volume, 0.25);
    }

    #[test]
    fn a_non_finite_volume_change_is_ignored() {
        let e = fresh();
        e.post(Event::NoteOn(patch(4, 0.5)));
        let _ = render_ms(&e, 1);
        e.post(Event::SetParam {
            id: 4,
            freq_hz: None,
            volume: Some(f32::NAN),
        });
        let out = render_ms(&e, 10);
        assert!(out.iter().all(|s| s.is_finite()), "the mix stays finite");
        let voices = unsafe { &*e.voices.get() };
        let v = voices.iter().find(|v| v.active && v.id == 4).unwrap();
        assert_eq!(v.volume, 0.5);
    }

    #[test]
    fn a_volume_change_ramps_over_about_five_ms_instead_of_jumping() {
        // Peak level over 0.5 ms windows: a 440 Hz square's half period
        // is ~50 samples, so each 22-sample window catches its plateau.
        fn levels(mono: &[f32]) -> Vec<f32> {
            mono.chunks(22)
                .map(|w| w.iter().fold(0.0f32, |m, s| m.max(s.abs())))
                .collect()
        }

        let e = fresh();
        // Quiet, so the soft clip stays near linear.
        e.post(Event::NoteOn(patch(3, 0.2)));
        let _ = render_ms(&e, 20); // settle on the sustain level
        let before = levels(&render_ms(&e, 5));
        let full = before.iter().copied().fold(0.0f32, f32::max);
        assert!(full > 0.05, "a held note sounds: {full}");

        e.post(Event::SetParam {
            id: 3,
            freq_hz: None,
            volume: Some(0.05),
        });
        let after = levels(&render_ms(&e, 15));
        let ratio = |w: usize| after[w] / full;
        // 0.5 ms in: barely moved, not already at a quarter.
        assert!(ratio(0) > 0.85, "no jump: {:?}", &after[..4]);
        // ~2.5 ms in: about halfway down.
        let mid = ratio(5);
        assert!((0.4..0.8).contains(&mid), "mid-ramp {mid}: {after:?}");
        // From ~6 ms on: settled at the new volume.
        for w in 12..after.len() {
            assert!(
                (ratio(w) - 0.25).abs() < 0.03,
                "settled at a quarter, window {w}: {after:?}"
            );
        }
    }

    #[test]
    fn stop_all_releases_every_voice() {
        let e = fresh();
        for id in 0..4 {
            e.post(Event::NoteOn(patch(id, 1.0)));
        }
        let mut buf = vec![0.0f32; 16 * 2];
        unsafe { e.render(&mut buf, 16) };
        e.post(Event::StopAll);
        unsafe { e.render(&mut buf, 16) };
        let voices = unsafe { &*e.voices.get() };
        assert!(voices.iter().filter(|v| v.active).all(|v| !v.gate));
    }

    #[test]
    fn stop_owner_releases_only_that_sequence() {
        let e = fresh();
        e.post(Event::NoteOn(Patch {
            owner: 11,
            ..patch(1, 1.0)
        }));
        e.post(Event::NoteOn(Patch {
            owner: 22,
            ..patch(2, 1.0)
        }));
        let mut buf = vec![0.0f32; 32 * 2];
        unsafe { e.render(&mut buf, 32) };

        e.post(Event::StopOwner { owner: 11 });
        let mut buf2 = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut buf2, 512) };

        let voices = unsafe { &*e.voices.get() };
        assert!(voices.iter().all(|v| !v.active || v.owner != 11));
        assert!(voices.iter().any(|v| v.active && v.owner == 22));
    }

    #[test]
    fn voice_stealing_when_all_slots_busy() {
        let e = fresh();
        // Fill every slot with sustained (ADSR-gated) voices.
        for id in 0..MAX_VOICES as u32 {
            e.post(Event::NoteOn(patch(id, 1.0)));
        }
        let mut buf = vec![0.0f32; 8 * 2];
        unsafe { e.render(&mut buf, 8) };
        // One more note-on must steal a slot, not be dropped.
        e.post(Event::NoteOn(patch(999, 1.0)));
        unsafe { e.render(&mut buf, 8) };
        let voices = unsafe { &*e.voices.get() };
        assert!(
            voices.iter().any(|v| v.active && v.id == 999),
            "new voice should have stolen a slot"
        );
    }

    #[test]
    fn soft_clip_keeps_a_hot_chord_off_the_rail_yet_passes_quiet_signals() {
        // Hot case: three full-scale-ish sustained voices that summed past
        // unity and used to flat-top against the +/-1 clamp (audible buzz).
        let e = fresh();
        for (i, f) in [261.63f32, 329.63, 392.00].iter().enumerate() {
            e.post(Event::NoteOn(Patch {
                id: i as u32 + 1,
                owner: 0,
                spec: SynthSpec::new(0, *f as i32, 0, 0.5),
                freq_hz: *f,
                volume: 0.5,
                shape: ModShape::Adsr,
                env: EnvSpec {
                    attack_ms: 8.0,
                    hold_ms: 0.0,
                    decay_ms: 140.0,
                    sustain: 0.8,
                    release_ms: 120.0,
                },
                slide_semitones: 0.0,
                slide_ms: 0.0,
                glide_from_semitones: 0.0,
                glide_ms: 0.0,
                model: None,
                tone: ToneSettings::default(),
                bus: Bus::Sfx,
            }));
        }
        let n = frames(500);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        // No sample is pinned to the rail in the sustain region (was ~3%).
        let railed = buf
            .iter()
            .skip(frames(200) * 2)
            .filter(|s| s.abs() >= 0.999_99)
            .count();
        assert_eq!(railed, 0, "soft-clip should not flat-top against the rail");
        // Still strictly bounded (tanh asymptote).
        assert!(buf.iter().all(|s| s.abs() < 1.0));

        // Quiet single voice passes through near-transparently: a lone 0.3
        // voice peaks near 0.3, not visibly squashed.
        let e2 = fresh();
        e2.post(Event::NoteOn(Patch {
            id: 1,
            owner: 0,
            spec: SynthSpec::new(0, 220, 0, 0.5),
            freq_hz: 220.0,
            volume: 0.3,
            shape: ModShape::Adsr,
            env: EnvSpec {
                attack_ms: 1.0,
                hold_ms: 0.0,
                decay_ms: 1.0,
                sustain: 1.0,
                release_ms: 5.0,
            },
            slide_semitones: 0.0,
            slide_ms: 0.0,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            model: None,
            tone: ToneSettings::default(),
            bus: Bus::Sfx,
        }));
        let mut q = vec![0.0f32; frames(100) * 2];
        unsafe { e2.render(&mut q, frames(100)) };
        let peak = q
            .iter()
            .skip(frames(10) * 2)
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(
            peak > 0.27 && peak < 0.31,
            "quiet voice peak {peak} should be ~0.3"
        );
    }

    #[test]
    fn slide_bends_pitch_upward_over_its_window() {
        // A sine with a +24 semitone slide over 100ms should oscillate
        // faster at the end of the window than at the start. Count zero
        // crossings in an early vs late mono segment.
        let e = fresh();
        e.post(Event::NoteOn(Patch {
            id: 1,
            owner: 0,
            spec: SynthSpec::new(0, 220, 0, 0.5), // sine
            freq_hz: 220.0,
            volume: 1.0,
            shape: ModShape::Adsr,
            env: EnvSpec {
                attack_ms: 0.0,
                hold_ms: 0.0,
                decay_ms: 0.0,
                sustain: 1.0,
                release_ms: 5.0,
            },
            slide_semitones: 24.0, // +2 octaves -> ~4x frequency
            slide_ms: 100.0,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            model: None,
            tone: ToneSettings::default(),
            bus: Bus::Sfx,
        }));
        let n = frames(100);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        let crossings = |range: std::ops::Range<usize>| {
            let mut c = 0;
            for i in (range.start + 1)..range.end {
                if (buf[i * 2] >= 0.0) != (buf[(i - 1) * 2] >= 0.0) {
                    c += 1;
                }
            }
            c
        };
        let early = crossings(0..frames(10)); // first 10ms (~base 220Hz)
        let late = crossings(frames(90)..n); // last 10ms (~880Hz)
        assert!(
            late > early * 2,
            "slide should raise pitch: early={early} late={late}"
        );
    }

    #[test]
    fn paused_render_is_silent_then_resumes_the_same_voice() {
        let e = fresh();
        e.post(Event::NoteOn(patch(1, 0.8))); // sustaining ADSR voice

        // Let it reach sustain, and confirm it's actually making sound.
        let mut warm = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut warm, frames(100)) };
        let peak = warm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "voice should be audible before pause: {peak}");

        // Paused: render must add nothing (additive mix => exact silence).
        e.set_paused(true);
        let mut buf = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut buf, frames(100)) };
        assert!(
            buf.iter().all(|s| *s == 0.0),
            "paused render must be silent"
        );

        // Resumed: the same sustained voice keeps sounding (state was frozen,
        // not torn down).
        e.set_paused(false);
        let mut after = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut after, frames(100)) };
        let peak = after.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "voice should resume audibly after pause: {peak}"
        );
    }

    #[test]
    fn render_adds_into_existing_buffer_contents() {
        let e = fresh();
        e.post(Event::NoteOn(patch(1, 1.0)));
        let mut buf = vec![0.25f32; 8 * 2]; // pretend other audio is present
        unsafe { e.render(&mut buf, 8) };
        // We add, never overwrite: every sample stayed >= the prior content
        // minus full-scale, and the buffer changed somewhere.
        assert!(buf.iter().any(|&s| (s - 0.25).abs() > 1e-6));
    }

    #[test]
    fn voice_rides_its_own_bus_master_not_the_other() {
        let music_patch = || {
            let mut p = patch(1, 1.0);
            p.bus = Bus::Music;
            p
        };

        // Music bus muted -> a lone Music voice is exact silence, even with the
        // Sfx master wide open. (Proves it isn't reading the Sfx master.)
        let e = fresh();
        e.set_music_volume(0.0);
        e.set_sfx_volume(1.0);
        e.post(Event::NoteOn(music_patch()));
        let mut buf = vec![0.0f32; 256 * 2];
        unsafe { e.render(&mut buf, 256) };
        assert!(
            buf.iter().all(|&s| s == 0.0),
            "muted music bus must silence a music voice"
        );

        // Music bus open, Sfx muted -> the same Music voice still sounds.
        // (Proves it isn't routed through the Sfx master.)
        let e2 = fresh();
        e2.set_music_volume(1.0);
        e2.set_sfx_volume(0.0);
        e2.post(Event::NoteOn(music_patch()));
        let mut buf2 = vec![0.0f32; 256 * 2];
        unsafe { e2.render(&mut buf2, 256) };
        assert!(
            buf2.iter().any(|&s| s.abs() > 0.01),
            "music voice should sound while its bus is up (sfx muted)"
        );

        // Symmetric check: an Sfx voice is silenced by the Sfx master while the
        // Music master is open.
        let e3 = fresh();
        e3.set_sfx_volume(0.0);
        e3.set_music_volume(1.0);
        e3.post(Event::NoteOn(patch(1, 1.0))); // Sfx by default
        let mut buf3 = vec![0.0f32; 256 * 2];
        unsafe { e3.render(&mut buf3, 256) };
        assert!(
            buf3.iter().all(|&s| s == 0.0),
            "muted sfx bus must silence an sfx voice"
        );
    }

    /// A sustaining sine at `freq_hz` with no bend and no glide.
    fn sine(id: u32, freq_hz: f32, attack_ms: f32) -> Patch {
        Patch {
            id,
            owner: 0,
            spec: SynthSpec::new(0, freq_hz.round() as i32, 0, 0.5),
            freq_hz,
            volume: 1.0,
            shape: ModShape::Adsr,
            env: EnvSpec {
                attack_ms,
                hold_ms: 0.0,
                decay_ms: 0.0,
                sustain: 1.0,
                release_ms: 5.0,
            },
            slide_semitones: 0.0,
            slide_ms: 0.0,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            model: None,
            tone: ToneSettings::default(),
            bus: Bus::Sfx,
        }
    }

    /// Renders `ms` milliseconds of mono output.
    fn render_ms(e: &AudioEngine, ms: usize) -> Vec<f32> {
        let n = frames(ms);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        buf.iter().step_by(2).copied().collect()
    }

    /// Pitch in Hz over a mono segment, from its zero crossings.
    fn pitch_hz(mono: &[f32]) -> f32 {
        let crossings = mono
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count();
        crossings as f32 / 2.0 / (mono.len() as f32 / SAMPLE_RATE as f32)
    }

    fn assert_near(hz: f32, want: f32, what: &str) {
        assert!(
            (hz - want).abs() < want * 0.08,
            "{what}: measured {hz} Hz, want ~{want} Hz"
        );
    }

    #[test]
    fn a_glide_starts_at_the_previous_pitch_and_reaches_its_own_over_glide_ms() {
        // An 880 Hz note gliding up from 440 Hz (12 semitones below) over 100 ms.
        let e = fresh();
        let mut p = sine(1, 880.0, 0.0);
        p.glide_from_semitones = -12.0;
        p.glide_ms = 100.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200);
        let ms = |a: usize, b: usize| &mono[frames(a)..frames(b)];
        assert!(
            pitch_hz(ms(0, 10)) < 520.0,
            "starts near 440 Hz: {}",
            pitch_hz(ms(0, 10))
        );
        assert_near(pitch_hz(ms(110, 200)), 880.0, "after the glide");
    }

    #[test]
    fn a_glide_adds_to_the_patch_bend() {
        // Glide up from -12 while the bend goes down to -12 over the same
        // window: the two offsets cancel into a steady 220 Hz.
        let e = fresh();
        let mut p = sine(1, 440.0, 0.0);
        p.glide_from_semitones = -12.0;
        p.glide_ms = 100.0;
        p.slide_semitones = -12.0;
        p.slide_ms = 100.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[..frames(50)]), 220.0, "first 50 ms");
        assert_near(pitch_hz(&mono[frames(50)..frames(100)]), 220.0, "50-100 ms");
        assert_near(pitch_hz(&mono[frames(100)..]), 220.0, "after both windows");
    }

    #[test]
    fn a_legato_glide_moves_a_held_voice_without_a_new_attack() {
        // A slow 50 ms attack: a retrigger would restart from silence.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 50.0)));
        let held = render_ms(&e, 100);
        assert_near(pitch_hz(&held[frames(50)..]), 440.0, "before the glide");

        e.post(Event::Glide {
            id: 1,
            freq_hz: 880.0,
            glide_ms: 100.0,
        });
        let mono = render_ms(&e, 250);
        let first = mono[..frames(10)]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(first > 0.5, "no new attack: first 10 ms peak {first}");
        assert!(
            pitch_hz(&mono[..frames(10)]) < 520.0,
            "starts at the held pitch: {}",
            pitch_hz(&mono[..frames(10)])
        );
        assert_near(pitch_hz(&mono[frames(110)..]), 880.0, "after the glide");
    }

    #[test]
    fn a_legato_glide_ignores_unknown_voices() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(Event::Glide {
            id: 99,
            freq_hz: 880.0,
            glide_ms: 10.0,
        });
        let mono = render_ms(&e, 100);
        assert_near(pitch_hz(&mono[frames(50)..]), 440.0, "untouched voice");
    }

    #[test]
    fn a_note_plays_at_its_pitch_on_a_48_khz_device() {
        // The device opens at 48 kHz: one second of output is 48 000
        // frames, and a 440 Hz sine crosses zero 880 times in it.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        let mut buf = vec![0.0f32; 48_000 * 2];
        unsafe { e.render(&mut buf, 48_000) };
        let crossings = buf
            .chunks(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count();
        assert!(
            (878..=882).contains(&crossings),
            "{crossings} zero crossings in one second, want ~880 (440 Hz)"
        );
    }

    /// A sustaining virtual-analog patch at `freq_hz`, set to a plain
    /// triangle (no detune, no square) so its zero crossings give its pitch.
    fn va(id: u32, freq_hz: f32) -> Patch {
        Patch {
            model: Some(ModelSettings {
                model: Model::Va,
                harmonics: 0.5,
                timbre: 0.0,
                morph: 0.0,
            }),
            ..sine(id, freq_hz, 0.0)
        }
    }

    fn peak(mono: &[f32]) -> f32 {
        mono.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_model_patch_sounds_at_its_pitch_as_one_voice() {
        let e = fresh();
        e.post(Event::NoteOn(va(7, 220.0)));
        let mono = render_ms(&e, 200);
        assert!(peak(&mono) > 0.3, "sounds: peak {}", peak(&mono));
        assert_near(pitch_hz(&mono[frames(20)..]), 220.0, "VA at 220 Hz");
        assert_eq!(e.active_owners().len(), 1, "one voice");

        e.post(Event::NoteOff { id: 7 });
        render_ms(&e, 50);
        assert!(e.active_owners().is_empty(), "the voice id stops it");
        assert_eq!(peak(&render_ms(&e, 10)), 0.0, "silent once stopped");
    }

    #[test]
    fn a_model_patch_follows_set_freq() {
        let e = fresh();
        e.post(Event::NoteOn(va(1, 220.0)));
        render_ms(&e, 20);
        e.post(Event::SetParam {
            id: 1,
            freq_hz: Some(440.0),
            volume: None,
        });
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(20)..]), 440.0, "retuned");
    }

    #[test]
    fn a_model_patch_slides_its_pitch() {
        let e = fresh();
        let mut p = va(1, 440.0);
        p.slide_semitones = -12.0;
        p.slide_ms = 50.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(100)..]), 220.0, "after the slide");
    }

    #[test]
    fn a_note_on_carrying_a_model_stays_a_small_copy_value() {
        fn is_copy<T: Copy>() {}
        is_copy::<Event>();
        // The ring holds RING_CAP of them; a note-on growing large would
        // grow the engine with it.
        assert!(
            size_of::<Event>() <= 128,
            "Event is {} bytes",
            size_of::<Event>()
        );
    }

    #[test]
    fn mixing_with_model_voices_playing_neither_allocates_nor_frees() {
        let e = fresh();
        let mut buf = vec![0.0f32; 4096 * 2];
        let before = alloc_counter::heap_calls();
        for id in 1..=MAX_VOICES as u32 + 2 {
            // More voices than slots: the last two steal. Every part
            // runs its whole tone: filter, aux, gate, amp.
            let mut p = va(id, 110.0 * id as f32);
            p.tone = ToneSettings {
                filter: Some(FilterType::BandPass),
                aux: 0.5,
                amp: 0.5,
                ..gate(0.5, 0.5)
            };
            e.post(Event::NoteOn(p));
        }
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::SetParam {
            id: 3,
            freq_hz: Some(300.0),
            volume: Some(0.5),
        });
        e.post(Event::NoteOff { id: 4 });
        e.post(Event::NoteOn(va(1, 220.0)));
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::StopAll);
        unsafe { e.render(&mut buf, 4096) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
        assert!(buf.iter().any(|s| *s != 0.0), "the voices sounded");
    }

    /// The power of `mono` at `hz` (Goertzel), to read one harmonic.
    fn power_at(mono: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in mono {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2) / (mono.len() as f32).powi(2)
    }

    /// A held VA part at 220 Hz with `tone`, played quietly so the mixer's
    /// soft clip stays out of the measurement; its 200 ms after the attack.
    fn render_tone(tone: ToneSettings) -> Vec<f32> {
        render_part(tone, 300)[frames(100)..].to_vec()
    }

    /// The first `ms` of a held VA part at 220 Hz with `tone`, played
    /// quietly.
    fn render_part(tone: ToneSettings, ms: usize) -> Vec<f32> {
        let e = fresh();
        let mut p = va(1, 220.0);
        p.volume = 0.1;
        p.model.as_mut().unwrap().timbre = 0.5;
        p.tone = tone;
        e.post(Event::NoteOn(p));
        render_ms(&e, ms)
    }

    /// Power at the 9th harmonic over the fundamental: brightness.
    fn brightness(mono: &[f32]) -> f32 {
        power_at(mono, 9.0 * 220.0) / power_at(mono, 220.0)
    }

    #[test]
    fn a_parts_low_pass_filter_cuts_its_upper_harmonics() {
        let open = brightness(&render_tone(ToneSettings::default()));
        let low = brightness(&render_tone(ToneSettings {
            filter: Some(FilterType::LowPass),
            cutoff: 0.4,
            ..ToneSettings::default()
        }));
        assert!(low < open / 30.0, "filtered {low}, unfiltered {open}");
    }

    /// The cutoff that centres the filter on `hz` (16 Hz at 0, an octave
    /// per tenth).
    fn cutoff_at(hz: f32) -> f32 {
        (hz / 16.0).log2() / 10.0
    }

    #[test]
    fn each_filter_type_shapes_a_parts_spectrum_its_own_way() {
        let tone = |filter, cutoff| {
            render_tone(ToneSettings {
                filter: Some(filter),
                cutoff,
                resonance: 0.5,
                ..ToneSettings::default()
            })
        };
        let open = render_tone(ToneSettings::default());
        let (h1, h5, h9) = (220.0, 5.0 * 220.0, 9.0 * 220.0);
        let ratio = |m: &[f32], a: f32, b: f32| power_at(m, a) / power_at(m, b);

        let high = tone(FilterType::HighPass, cutoff_at(1000.0));
        assert!(
            brightness(&high) > brightness(&open) * 30.0,
            "high-pass keeps the top, drops the fundamental"
        );
        let band = tone(FilterType::BandPass, cutoff_at(h5));
        assert!(
            ratio(&band, h5, h1) > ratio(&open, h5, h1) * 10.0
                && ratio(&band, h5, h9) > ratio(&open, h5, h9) * 10.0,
            "band-pass keeps the harmonic at its cutoff over both sides"
        );
        let notch = tone(FilterType::Notch, cutoff_at(h5));
        assert!(
            ratio(&notch, h5, h1) < ratio(&open, h5, h1) / 10.0
                && ratio(&notch, h5, h9) < ratio(&open, h5, h9) / 10.0,
            "notch drops the harmonic at its cutoff and keeps both sides"
        );
    }

    fn rms(mono: &[f32]) -> f32 {
        (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt()
    }

    #[test]
    fn a_parts_amp_level_scales_it() {
        let full = rms(&render_tone(ToneSettings::default()));
        let quarter = rms(&render_tone(ToneSettings {
            amp: 0.25,
            ..ToneSettings::default()
        }));
        assert!(full > 0.01, "sounds: {full}");
        assert!(
            (quarter / full - 0.25).abs() < 0.01,
            "amp 0.25 plays at {} of full",
            quarter / full
        );
    }

    #[test]
    fn a_parts_aux_control_crossfades_from_main_to_aux_output() {
        let aux = |aux| {
            render_tone(ToneSettings {
                aux,
                ..ToneSettings::default()
            })
        };
        let (main, half, variant) = (aux(0.0), aux(0.5), aux(1.0));
        assert_eq!(main, render_tone(ToneSettings::default()), "0 by default");
        let diff = main.iter().zip(&variant).map(|(a, b)| (a - b).abs());
        assert!(
            diff.fold(0.0f32, f32::max) > 0.05,
            "the aux output is another sound"
        );
        // Mid-way is half of each (to within the mixer's soft clip).
        for ((m, h), v) in main.iter().zip(&half).zip(&variant) {
            assert!((h - (m + v) / 2.0).abs() < 1e-3, "{h} vs {m} and {v}");
        }
    }

    /// RMS level of `mono` between `a` and `b` ms.
    fn level(mono: &[f32], a: usize, b: usize) -> f32 {
        rms(&mono[frames(a)..frames(b)])
    }

    fn gate(decay: f32, colour: f32) -> ToneSettings {
        ToneSettings {
            low_pass_gate: Some(GateSettings { decay, colour }),
            ..ToneSettings::default()
        }
    }

    #[test]
    fn without_the_low_pass_gate_a_held_parts_level_comes_from_its_envelope() {
        // The held envelope sustains at full: so does the part.
        let m = render_part(ToneSettings::default(), 1000);
        let (early, late) = (level(&m, 100, 200), level(&m, 900, 1000));
        assert!(
            (late / early - 1.0).abs() < 0.1,
            "level {early} early, {late} late"
        );
    }

    #[test]
    fn the_low_pass_gate_closes_a_parts_level_and_filter_after_each_note_on() {
        let m = render_part(gate(0.5, 0.0), 1000);
        let (early, late) = (level(&m, 5, 50), level(&m, 600, 700));
        assert!(early > 0.01, "sounds at the note-on: {early}");
        assert!(late < early / 10.0, "level {early} early, {late} late");
        let (bright, dull) = (
            brightness(&m[frames(5)..frames(50)]),
            brightness(&m[frames(200)..frames(300)]),
        );
        assert!(
            dull < bright / 10.0,
            "brightness {bright} early, {dull} later"
        );
    }

    #[test]
    fn a_closed_low_pass_gate_renders_no_subnormal_samples() {
        let tone = ToneSettings {
            filter: Some(FilterType::LowPass),
            resonance: 1.0,
            ..gate(0.2, 0.0)
        };
        let m = render_part(tone, 3000);
        assert!(
            m.iter().all(|s| *s == 0.0 || s.is_normal()),
            "a subnormal sample after the gate closed"
        );
    }

    #[test]
    fn a_longer_low_pass_gate_decay_rings_longer() {
        let short = level(&render_part(gate(0.3, 0.0), 500), 300, 400);
        let long = level(&render_part(gate(0.7, 0.0), 500), 300, 400);
        assert!(long > short * 3.0, "decay 0.7 at {long}, 0.3 at {short}");
    }

    #[test]
    fn the_low_pass_gate_colour_lets_more_of_the_top_through() {
        let dark = render_part(gate(0.5, 0.0), 400);
        let light = render_part(gate(0.5, 1.0), 400);
        let tail = |m: &[f32]| brightness(&m[frames(200)..frames(300)]);
        assert!(
            tail(&light) > tail(&dark) * 10.0,
            "colour 1 {}, colour 0 {}",
            tail(&light),
            tail(&dark)
        );
    }

    #[test]
    fn resonance_rings_a_parts_filter_at_its_cutoff() {
        let h5 = 5.0 * 220.0;
        let at = |resonance| {
            let m = render_tone(ToneSettings {
                filter: Some(FilterType::LowPass),
                cutoff: cutoff_at(h5),
                resonance,
                ..ToneSettings::default()
            });
            power_at(&m, h5) / power_at(&m, 220.0)
        };
        assert!(at(1.0) > at(0.0) * 100.0, "{} vs {}", at(1.0), at(0.0));
    }

    #[test]
    fn a_model_voice_decaying_to_silence_renders_no_subnormal_samples() {
        let e = fresh();
        let mut p = va(1, 220.0);
        p.shape = ModShape::Ahd;
        p.env.decay_ms = 2000.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 2500);
        assert!(peak(&mono) > 0.3);
        assert!(
            mono.iter().all(|s| *s == 0.0 || s.is_normal()),
            "a subnormal sample in the decay"
        );
        assert!(e.active_owners().is_empty(), "the decay ended the voice");
    }
}

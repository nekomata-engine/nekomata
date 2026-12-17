//! The pure animation core (ADR 0015): which **animation frame** shows
//! at a time, and which **animation events** a time range crosses.
//!
//! It knows nothing of Lua. The `anim` engine table
//! (`src/api/anim_lua.rs`) converts a game's animation table into
//! an [`Animation`] and calls in here, and the animation editor's preview
//! calls the same functions on its parsed document, so the preview and
//! the game can't disagree.

/// How an **animation** behaves past its last **animation frame**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Wraps to the first frame forever, in both directions of time.
    Loop,
    /// Plays once, then holds its last frame.
    Once,
}

impl Mode {
    /// What a mode must be: the message for any value that isn't one,
    /// after the caller says where the value sits.
    pub const RULE: &'static str = "must be \"loop\" or \"once\"";

    /// The mode named `name` as an animation file writes it, or
    /// [`Mode::RULE`].
    pub fn from_name(name: &str) -> Result<Mode, &'static str> {
        match name {
            "loop" => Ok(Mode::Loop),
            "once" => Ok(Mode::Once),
            _ => Err(Self::RULE),
        }
    }
}

/// A number as Lua holds it. LuaJIT has no integer subtype, and a file
/// may write a whole number as `125.0`, so both forms are read alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    /// The number as an integer, if it is a whole number that converts
    /// exactly.
    fn whole(self) -> Option<i64> {
        match self {
            Number::Integer(i) => Some(i),
            Number::Float(n) if n.fract() == 0.0 && n.abs() < 2f64.powi(53) => Some(n as i64),
            Number::Float(_) => None,
        }
    }
}

/// One step of an **animation**: a sprite index held for `ms`
/// milliseconds, with an optional **animation event** fired as it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationFrame {
    pub spr: i64,
    /// Always at least 1.
    pub ms: u32,
    pub event: Option<String>,
}

impl AnimationFrame {
    /// A frame's `spr` from its value (`None` when it isn't a number), or
    /// what `spr` must be, for the caller to prefix with where it sits.
    pub fn spr_from(value: Option<Number>) -> Result<i64, &'static str> {
        value
            .and_then(Number::whole)
            .ok_or("must be an integer sprite index")
    }

    /// A frame's `ms` from its value (`None` when it isn't a number), or
    /// what `ms` must be, for the caller to prefix with where it sits.
    pub fn ms_from(value: Option<Number>) -> Result<u32, &'static str> {
        value
            .and_then(Number::whole)
            .and_then(|ms| u32::try_from(ms).ok())
            .filter(|&ms| ms >= 1)
            .ok_or("must be a positive integer")
    }
}

/// A named animation's playable data (the name lives in the file that
/// holds it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animation {
    pub mode: Mode,
    pub frames: Vec<AnimationFrame>,
}

impl Animation {
    /// Total length of one pass, in ms.
    pub fn total_ms(&self) -> u64 {
        self.frames.iter().map(|f| u64::from(f.ms)).sum()
    }

    /// How far into its current pass the animation is at `t` seconds, in
    /// ms: a `loop` animation wraps back to 0 every pass (negative `t`
    /// too), a `once` animation stops at its end. `None` with no frames.
    /// `t` must be finite.
    #[cfg_attr(
        not(any(desktop, test)),
        expect(dead_code, reason = "only the desktop tools window shows it")
    )]
    pub fn pass_ms(&self, t: f64) -> Option<f64> {
        if self.frames.is_empty() {
            return None;
        }
        let total = self.total_ms() as f64;
        let ms = t * 1000.0;
        Some(match self.mode {
            Mode::Loop => ms.rem_euclid(total),
            Mode::Once => ms.clamp(0.0, total),
        })
    }

    /// The frame showing at `t` seconds, or `None` when there are no
    /// frames. A `loop` animation wraps (negative `t` too); a `once`
    /// animation shows its first frame before 0 and holds its last frame
    /// from its end onward. `t` must be finite.
    pub fn frame_at(&self, t: f64) -> Option<&AnimationFrame> {
        let last = self.frames.last()?;
        let total = self.total_ms() as f64 / 1000.0;
        let t = match self.mode {
            Mode::Loop => t.rem_euclid(total),
            Mode::Once if t >= total => return Some(last),
            Mode::Once => t,
        };
        let mut end_ms = 0u64;
        for frame in &self.frames {
            end_ms += u64::from(frame.ms);
            if end_ms as f64 / 1000.0 > t {
                return Some(frame);
            }
        }
        // Rounding in `rem_euclid` can land exactly on `total`.
        Some(last)
    }

    /// The animation events of frames whose start falls in the half-open
    /// range `[t0, t1)` seconds, in time order. A `loop` animation reports
    /// every cycle the range spans; a `once` animation only its first
    /// pass. An empty or backward range reports nothing, and so does an
    /// animation with no events, over any range. `t0` and `t1` must be
    /// finite.
    ///
    /// A `loop` animation with events refuses a range longer than
    /// [`MAX_EVENT_CYCLES`] cycles rather than drop or merge any: the
    /// list would grow with the range, so an absurd range would hang.
    pub fn events_between(&self, t0: f64, t1: f64) -> Result<Vec<&str>, RangeTooLong> {
        let mut out = Vec::new();
        if t1 <= t0 || !self.frames.iter().any(|f| f.event.is_some()) {
            return Ok(out);
        }
        let total_ms = self.total_ms();
        let total = total_ms as f64 / 1000.0;
        if self.mode == Mode::Loop {
            let cycles = (t1 - t0) / total;
            if cycles > MAX_EVENT_CYCLES as f64 {
                return Err(RangeTooLong { cycles });
            }
        }
        let cycles = match self.mode {
            // One cycle either side absorbs rounding in the division; the
            // exact range check below decides.
            Mode::Loop => ((t0 / total).floor() - 1.0, (t1 / total).floor() + 1.0),
            Mode::Once => (0.0, 0.0),
        };
        // Counting in integers ends the loop even where `k + 1.0 == k`.
        let count = (cycles.1 - cycles.0) as u64;
        for i in 0..=count {
            let k = cycles.0 + i as f64;
            let mut start_ms = 0u64;
            for frame in &self.frames {
                let start = (k * total_ms as f64 + start_ms as f64) / 1000.0;
                if let Some(event) = &frame.event
                    && start >= t0
                    && start < t1
                {
                    out.push(event.as_str());
                }
                start_ms += u64::from(frame.ms);
            }
        }
        Ok(out)
    }
}

/// The most cycles of a `loop` animation one events query spans. Even a
/// 1 ms cycle allows a 10 s range, far beyond any game frame's `dt`.
pub const MAX_EVENT_CYCLES: u64 = 10_000;

/// An events query over more than [`MAX_EVENT_CYCLES`] cycles of a `loop`
/// animation with events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeTooLong {
    pub cycles: f64,
}

impl std::fmt::Display for RangeTooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the range spans {:.0} cycles of a loop animation with events; \
             at most {MAX_EVENT_CYCLES} are reported at once",
            self.cycles.ceil()
        )
    }
}

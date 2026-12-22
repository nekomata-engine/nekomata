//! A sample part's controls as an instrument's Lua table sets them: its
//! **play mode** and the stretch it plays (ADR 0033).

use super::{Fraction, MAX_SLICES, SampleName, SampleSettings};

/// A sample part's **play mode**: how it runs through its stretch, from
/// `start` for `length`. Its loop runs from `loop_start` to the stretch's
/// end. A mode that plays once ends the part at its end; a looping one
/// loops until the level modulator releases the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PlayMode {
    /// From the start to the end, once.
    #[default]
    Forward,
    /// From the end back to the start, once.
    Reverse,
    /// From the start to the end, then the loop over and over.
    ForwardLoop,
    /// From the end back to the loop start, over and over.
    ReverseLoop,
    /// From the start to the end, then back and forth over the loop.
    PingPong,
    /// From the end back to the loop start, then back and forth over the
    /// loop.
    ReversePingPong,
}

impl PlayMode {
    /// Every play mode: (Lua name, Lua value, variant), numbered as step
    /// commands number them.
    pub(crate) const LUA_CONSTS: &'static [(&'static str, i32, PlayMode)] = &[
        ("FORWARD", 0, PlayMode::Forward),
        ("REVERSE", 1, PlayMode::Reverse),
        ("FORWARD_LOOP", 2, PlayMode::ForwardLoop),
        ("REVERSE_LOOP", 3, PlayMode::ReverseLoop),
        ("PING_PONG", 4, PlayMode::PingPong),
        ("REVERSE_PING_PONG", 5, PlayMode::ReversePingPong),
    ];

    /// The play mode a Lua constant's value names, or `None`.
    pub(crate) fn from_lua_value(v: i32) -> Option<Self> {
        Self::LUA_CONSTS
            .iter()
            .find(|(_, n, _)| *n == v)
            .map(|(_, _, m)| *m)
    }

    /// The mode in words, for the song editor's Step panel.
    #[cfg(any(desktop, test))]
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::Forward => "forward, once",
            Self::Reverse => "reverse, once",
            Self::ForwardLoop => "forward loop",
            Self::ReverseLoop => "reverse loop",
            Self::PingPong => "ping-pong",
            Self::ReversePingPong => "reverse ping-pong",
        }
    }

    /// Whether it starts at the stretch's end, playing backwards.
    pub(crate) fn starts_reversed(self) -> bool {
        matches!(
            self,
            Self::Reverse | Self::ReverseLoop | Self::ReversePingPong
        )
    }

    /// Whether it loops rather than ending.
    pub(crate) fn loops(self) -> bool {
        !matches!(self, Self::Forward | Self::Reverse)
    }

    /// Whether its loop turns back at each end rather than jumping.
    pub(crate) fn ping_pongs(self) -> bool {
        matches!(self, Self::PingPong | Self::ReversePingPong)
    }
}

/// A sample part's controls, each set: its play mode, its stretch
/// (fractions of the sample, or of its slice), how many slices it cuts
/// the sample into and how far it lowers the sample's rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SampleControls {
    pub(crate) play_mode: PlayMode,
    pub(crate) start: f32,
    pub(crate) loop_start: f32,
    pub(crate) length: f32,
    pub(crate) slices: u8,
    pub(crate) degrade: f32,
}

impl SampleControls {
    /// What a part's table leaving them unset plays: forward, once, the
    /// whole sample, looping from its start, unsliced, at its own rate.
    pub(crate) const DEFAULT: Self = Self {
        play_mode: PlayMode::Forward,
        start: 0.0,
        loop_start: 0.0,
        length: 1.0,
        slices: 1,
        degrade: 0.0,
    };
}

/// A part's sample controls from its Lua table, each optional: the
/// `play_mode`, `start`, `loop_start`, `length`, `slices` and `degrade`
/// keys.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SampleControlOpts {
    pub(crate) play_mode: Option<PlayMode>,
    pub(crate) start: Option<f32>,
    pub(crate) loop_start: Option<f32>,
    pub(crate) length: Option<f32>,
    /// How many equal slices the part cuts its sample into,
    /// `1..=MAX_SLICES`.
    pub(crate) slices: Option<u8>,
    /// How far the part lowers its sample's rate; the reader refuses it
    /// on a model part.
    pub(crate) degrade: Option<f32>,
}

impl SampleControlOpts {
    /// Reads the controls from a part's table. An unknown play mode, a
    /// position that isn't a number from 0 to 1, or a slice count that
    /// isn't a whole number from 1 to [`MAX_SLICES`], is an error.
    pub(crate) fn from_lua_table(opts: &mlua::Table) -> mlua::Result<Self> {
        let play_mode = match opts.get::<Option<i32>>("play_mode")? {
            None => None,
            Some(v) => Some(PlayMode::from_lua_value(v).ok_or_else(|| {
                mlua::Error::runtime(format!(
                    "unknown play mode {v}: use a play mode constant such as synth.FORWARD_LOOP"
                ))
            })?),
        };
        let fraction = |key: &str| -> mlua::Result<Option<f32>> {
            match opts.get::<Option<f32>>(key)? {
                Some(f) if !(0.0..=1.0).contains(&f) => Err(mlua::Error::runtime(format!(
                    "{key} must be a fraction of the sample from 0 to 1, got {f}"
                ))),
                v => Ok(v),
            }
        };
        Ok(Self {
            play_mode,
            start: fraction("start")?,
            loop_start: fraction("loop_start")?,
            length: fraction("length")?,
            slices: read_slices(opts)?,
            degrade: opts.get::<Option<f32>>("degrade")?,
        })
    }

    /// The controls, each unset one at its [`SampleControls::DEFAULT`].
    pub(crate) fn resolve(self) -> SampleControls {
        let d = SampleControls::DEFAULT;
        SampleControls {
            play_mode: self.play_mode.unwrap_or(d.play_mode),
            start: self.start.unwrap_or(d.start),
            loop_start: self.loop_start.unwrap_or(d.loop_start),
            length: self.length.unwrap_or(d.length),
            slices: self.slices.unwrap_or(d.slices),
            degrade: self.degrade.unwrap_or(d.degrade),
        }
    }

    /// The settings of a part playing `name` under these controls (see
    /// [`SampleControlOpts::resolve`]).
    pub(crate) fn settings(self, name: SampleName) -> SampleSettings {
        let c = self.resolve();
        SampleSettings {
            name,
            play_mode: c.play_mode,
            start: Fraction::new(c.start),
            loop_start: Fraction::new(c.loop_start),
            length: Fraction::new(c.length),
            slices: c.slices,
            degrade: Fraction::new(c.degrade),
        }
    }
}

/// A part's `slices` key: a whole number from 1 to [`MAX_SLICES`].
fn read_slices(opts: &mlua::Table) -> mlua::Result<Option<u8>> {
    let Some(n) = opts.get::<Option<f64>>("slices")? else {
        return Ok(None);
    };
    if n.fract() == 0.0 && (1.0..=f64::from(MAX_SLICES)).contains(&n) {
        Ok(Some(n as u8))
    } else {
        Err(mlua::Error::runtime(format!(
            "`slices` must be a whole number from 1 to {MAX_SLICES}, not {n}"
        )))
    }
}

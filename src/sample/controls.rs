//! A sample part's controls as an instrument's Lua table sets them: its
//! **play mode** and the stretch it plays (ADR 0033).

use super::{Fraction, SampleName, SampleSettings};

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

/// A part's sample controls from its Lua table, each optional: the
/// `play_mode`, `start`, `loop_start` and `length` keys.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SampleControlOpts {
    pub(crate) play_mode: Option<PlayMode>,
    pub(crate) start: Option<f32>,
    pub(crate) loop_start: Option<f32>,
    pub(crate) length: Option<f32>,
}

impl SampleControlOpts {
    /// Reads the controls from a part's table. An unknown play mode, or a
    /// position that isn't a number from 0 to 1, is an error.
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
        })
    }

    /// The settings of a part playing `name` under these controls; unset,
    /// it plays forward, once, the whole sample, looping from its start.
    pub(crate) fn settings(self, name: SampleName) -> SampleSettings {
        let fraction = |v: Option<f32>, default: f32| Fraction::new(v.unwrap_or(default));
        SampleSettings {
            name,
            play_mode: self.play_mode.unwrap_or_default(),
            start: fraction(self.start, 0.0),
            loop_start: fraction(self.loop_start, 0.0),
            length: fraction(self.length, 1.0),
            slices: 1,
            degrade: Fraction::new(0.0),
        }
    }
}

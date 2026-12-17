//! Step commands (ADR 0023): a three-letter type and a two-hex-digit value
//! a step carries, written `cmd = "ARP37"`. This module is the one table
//! of them: the types, which kind of step allows each, the parser
//! `pattern.compile` and the pattern editor share, and the Step panel's
//! line on what a command's value does. What a command *does* lives in the
//! pattern player.

use crate::audio_engine::SoundControl;
use std::fmt;

/// A step command's type. In ADR 0023's order, which [`COMMANDS`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandType {
    Arp,
    Ret,
    Del,
    Kil,
    Off,
    Cha,
    Hop,
    Tpo,
    Pit,
    Psl,
    Pbn,
    Pvb,
    Har,
    Tbr,
    Mor,
    Cut,
    Res,
    Aux,
}

/// One step command: its type and its value, `0x00..=0xFF`. A step holds
/// at most one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepCommand {
    pub kind: CommandType,
    pub value: u8,
}

/// The kind of step a command sits on; each type allows some of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    Note,
    Tie,
    Rest,
}

/// What the table says about one command type.
#[derive(Debug)]
pub struct CommandInfo {
    pub kind: CommandType,
    /// The three letters a file writes.
    pub name: &'static str,
    /// The kinds of step that may carry it.
    pub allowed: &'static [StepKind],
}

const fn info(kind: CommandType, name: &'static str, allowed: &'static [StepKind]) -> CommandInfo {
    CommandInfo {
        kind,
        name,
        allowed,
    }
}

const ALL: &[StepKind] = &[StepKind::Note, StepKind::Tie, StepKind::Rest];
const NOTE_TIE: &[StepKind] = &[StepKind::Note, StepKind::Tie];
const NOTE: &[StepKind] = &[StepKind::Note];

/// Every step command type, in [`CommandType`]'s order (ADR 0023's): the
/// order the editor cycles through them.
pub const COMMANDS: [CommandInfo; 18] = {
    use CommandType::*;
    [
        info(Arp, "ARP", NOTE_TIE),
        info(Ret, "RET", NOTE),
        info(Del, "DEL", ALL),
        info(Kil, "KIL", ALL),
        info(Off, "OFF", NOTE_TIE),
        info(Cha, "CHA", NOTE),
        info(Hop, "HOP", ALL),
        info(Tpo, "TPO", ALL),
        info(Pit, "PIT", NOTE),
        info(Psl, "PSL", NOTE),
        info(Pbn, "PBN", NOTE_TIE),
        info(Pvb, "PVB", NOTE_TIE),
        info(Har, "HAR", ALL),
        info(Tbr, "TBR", ALL),
        info(Mor, "MOR", ALL),
        info(Cut, "CUT", ALL),
        info(Res, "RES", ALL),
        info(Aux, "AUX", ALL),
    ]
};

impl CommandType {
    /// The type's row of [`COMMANDS`].
    pub fn info(self) -> &'static CommandInfo {
        &COMMANDS[self as usize]
    }

    /// Whether a step of `kind` may carry this type (ADR 0023's table).
    pub fn allowed_on(self, kind: StepKind) -> bool {
        self.info().allowed.contains(&kind)
    }

    /// The sound control a sound command sets (ADR 0024); `None` for the
    /// other types.
    pub fn sound_control(self) -> Option<SoundControl> {
        use CommandType::*;
        Some(match self {
            Har => SoundControl::Harmonics,
            Tbr => SoundControl::Timbre,
            Mor => SoundControl::Morph,
            Cut => SoundControl::Cutoff,
            Res => SoundControl::Resonance,
            Aux => SoundControl::Aux,
            Arp | Ret | Del | Kil | Off | Cha | Hop | Tpo | Pit | Psl | Pbn | Pvb => return None,
        })
    }
}

/// The editor's command column picks types with these; the engine never
/// needs them.
#[cfg(desktop)]
impl CommandType {
    /// The types a step of `kind` allows whose names start with `prefix`,
    /// in [`COMMANDS`]' order.
    pub fn matching(prefix: &str, kind: StepKind) -> impl Iterator<Item = CommandType> {
        COMMANDS
            .iter()
            .filter(move |c| c.name.starts_with(prefix) && c.kind.allowed_on(kind))
            .map(|c| c.kind)
    }

    /// The type `by` places from `from` through those a step of `kind`
    /// allows, in [`COMMANDS`]' order, wrapping round. From no type, 1 is
    /// the first and -1 the last. `None` only for `by` 0 from no type.
    pub fn cycle(from: Option<CommandType>, kind: StepKind, by: i32) -> Option<CommandType> {
        let allowed: Vec<CommandType> = Self::matching("", kind).collect();
        let n = allowed.len() as i32;
        let at = match from.and_then(|f| allowed.iter().position(|&a| a == f)) {
            Some(i) => i as i32 + by,
            None if by > 0 => by - 1,
            None if by < 0 => by,
            None => return None,
        };
        Some(allowed[at.rem_euclid(n) as usize])
    }
}

/// How a type reads its two hex digits.
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueForm {
    /// One number, 00–FF.
    Byte,
    /// One signed number: 00–7F up, 80–FF down (`PIT`, `PBN`).
    Signed,
    /// Two numbers, a digit each: `xy` (`ARP`, `RET`, `PVB`).
    Digits,
}

#[cfg(desktop)]
impl CommandType {
    /// How the type reads its value.
    pub fn value_form(self) -> ValueForm {
        use CommandType::*;
        match self {
            Pit | Pbn => ValueForm::Signed,
            Arp | Ret | Pvb => ValueForm::Digits,
            Del | Kil | Off | Cha | Hop | Tpo | Psl | Har | Tbr | Mor | Cut | Res | Aux => {
                ValueForm::Byte
            }
        }
    }
}

impl StepCommand {
    /// The command with its value moved by `by`, kept in `0x00..=0xFF`.
    #[cfg(desktop)]
    pub fn nudged(self, by: i32) -> Self {
        Self {
            value: (i32::from(self.value) + by).clamp(0, 0xFF) as u8,
            ..self
        }
    }

    /// Reads `text` as a command for a step of `kind`: three upper-case
    /// letters naming a type that `kind` allows, then two upper-case hex
    /// digits. A value that does nothing is fine (ADR 0023). The error
    /// reads after "track 'x': step n: ".
    pub fn parse(text: &str, kind: StepKind) -> Result<Self, String> {
        let well_formed = text.len() == 5
            && text.bytes().take(3).all(|b| b.is_ascii_uppercase())
            && text
                .bytes()
                .skip(3)
                .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'));
        if !well_formed {
            return Err(format!(
                "cmd \"{text}\" must be a type and two hex digits, like \"KIL03\""
            ));
        }
        let (name, value) = text.split_at(3);
        let Some(info) = COMMANDS.iter().find(|c| c.name == name) else {
            return Err(format!("cmd \"{text}\": there is no step command {name}"));
        };
        if !info.kind.allowed_on(kind) {
            return Err(format!("cmd \"{text}\": {name} isn't allowed on a {kind}"));
        }
        let value = u8::from_str_radix(value, 16).expect("checked: two hex digits");
        Ok(Self {
            kind: info.kind,
            value,
        })
    }
}

/// The Step panel's line on what a command does, read from its value.
#[cfg(any(desktop, test))]
impl StepCommand {
    /// What this command does with its value, in a line short enough for
    /// the Step panel: `RET83` is "every 3 ticks, volume +1/16 each".
    pub fn explain(self) -> String {
        use CommandType::*;
        let v = self.value;
        let (x, y) = (v >> 4, v & 0xF);
        let ticks = |n: u8| {
            if n == 1 {
                "1 tick".into()
            } else {
                format!("{n} ticks")
            }
        };
        let semitones = |n: f32| {
            let unit = if n.abs() == 1.0 {
                "semitone"
            } else {
                "semitones"
            };
            format!("{n:+} {unit}")
        };
        let last_tick = 5;
        let past_step = || "past the step's 6 ticks: nothing".to_string();
        let percent = (f32::from(v) * 100.0 / 255.0).round();
        let level = |what: &str| format!("set {what} to {percent}%");
        let nothing = match self.kind {
            Arp | Ret | Del | Tpo | Pit | Psl | Pbn => v == 0,
            Pvb => x == 0 || y == 0,
            _ => false,
        };
        if nothing {
            return "does nothing".into();
        }
        match self.kind {
            Arp => format!("arpeggio: note, +{x}, +{y} semitones"),
            Ret if y == 0 && x > last_tick => format!("a plain note: {} is a step", ticks(x)),
            Ret if y == 0 => format!("once more after {}", ticks(x)),
            Ret if y > last_tick => format!("a plain note: {} is a step", ticks(y)),
            Ret => {
                let every = format!("every {}", ticks(y));
                match x {
                    0 => every,
                    1..=7 => format!("{every}, volume -{x}/16 each"),
                    _ => format!("{every}, volume +{}/16 each", x - 7),
                }
            }
            Del if v > last_tick => format!("delay the step {}, the most", ticks(last_tick)),
            Del => format!("delay the step {}", ticks(v)),
            Kil | Off if v > last_tick => past_step(),
            Kil if v == 0 => "stop the voice dead at once".into(),
            Kil => format!("stop the voice dead after {}", ticks(v)),
            Off => format!("release the voice after {}", ticks(v)),
            Cha => match v {
                0 => "never play: the track holds".into(),
                0xFF => "always play".into(),
                _ => format!("play {percent}% of the time, else hold"),
            },
            Hop => format!("then jump this track to step {v}"),
            Tpo => format!("set the pattern tempo to {v} bpm"),
            Pit => format!("transpose {}", semitones(f32::from(v as i8))),
            Psl => format!("glide into the note over {}", ticks(v)),
            Pbn => format!("bend {:+} semitone a tick", f32::from(v as i8) / 16.0),
            Pvb => format!(
                "vibrato: every {} ticks, ±{} semitone",
                round2(64.0 / f32::from(x)),
                round2(f32::from(y) / 8.0)
            ),
            Har => level("the model's harmonics"),
            Tbr => level("the model's timbre"),
            Mor => level("the model's morph"),
            Cut => level("the filter cutoff"),
            Res => level("the filter resonance"),
            Aux => level("the aux mix"),
        }
    }
}

/// `n` to at most two decimals, without trailing zeros: 21.33, 0.25, 16.
#[cfg(any(desktop, test))]
fn round2(n: f32) -> String {
    let text = format!("{n:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How a file writes it: `KIL03`.
impl fmt::Display for StepCommand {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{:02X}", self.kind.info().name, self.value)
    }
}

impl fmt::Display for StepKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            StepKind::Note => "note",
            StepKind::Tie => "tie",
            StepKind::Rest => "rest",
        })
    }
}

/// The error for a `cmd` that isn't a string; `got` is its type's name.
pub fn non_string_error(got: &str) -> String {
    format!("cmd must be a string like \"KIL03\", got a {got}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_lists_each_type_in_its_own_row() {
        for (i, info) in COMMANDS.iter().enumerate() {
            assert_eq!(info.kind as usize, i, "{} is out of order", info.name);
        }
    }

    #[test]
    fn a_command_writes_back_as_it_was_read() {
        for text in ["ARP37", "KIL00", "TPOFF", "AUX0A"] {
            let cmd = StepCommand::parse(text, StepKind::Note).unwrap();
            assert_eq!(cmd.to_string(), text);
        }
    }

    #[test]
    fn cycling_wraps_through_the_types_a_kind_allows() {
        use CommandType::*;
        let rest = |from, by| CommandType::cycle(from, StepKind::Rest, by);
        assert_eq!(rest(None, 1), Some(Del));
        assert_eq!(rest(None, -1), Some(Aux));
        assert_eq!(rest(Some(Kil), 1), Some(Hop), "OFF isn't on a rest");
        assert_eq!(rest(Some(Aux), 1), Some(Del));
        assert_eq!(rest(Some(Del), -2), Some(Res));
        assert_eq!(rest(None, 0), None);
        assert_eq!(CommandType::cycle(None, StepKind::Note, 1), Some(Arp));
    }

    #[test]
    fn a_nudged_value_stays_a_byte() {
        let kil = |value| StepCommand {
            kind: CommandType::Kil,
            value,
        };
        assert_eq!(kil(0x10).nudged(-16), kil(0));
        assert_eq!(kil(0x02).nudged(-16), kil(0));
        assert_eq!(kil(0xF8).nudged(16), kil(0xFF));
    }

    /// What the Step panel says `text` does.
    fn explained(text: &str) -> String {
        let cmd = COMMANDS
            .iter()
            .find(|c| c.name == &text[..3])
            .map(|c| StepCommand {
                kind: c.kind,
                value: u8::from_str_radix(&text[3..], 16).unwrap(),
            })
            .unwrap();
        cmd.explain()
    }

    #[test]
    fn a_value_that_does_nothing_says_so() {
        for text in [
            "ARP00", "RET00", "DEL00", "TPO00", "PIT00", "PSL00", "PBN00", "PVB40", "PVB04",
        ] {
            assert_eq!(explained(text), "does nothing", "{text}");
        }
    }

    #[test]
    fn tick_commands_explain_their_ticks() {
        assert_eq!(explained("DEL03"), "delay the step 3 ticks");
        assert_eq!(explained("DEL01"), "delay the step 1 tick");
        assert_eq!(explained("DEL09"), "delay the step 5 ticks, the most");
        assert_eq!(explained("KIL00"), "stop the voice dead at once");
        assert_eq!(explained("KIL02"), "stop the voice dead after 2 ticks");
        assert_eq!(explained("OFF04"), "release the voice after 4 ticks");
        assert_eq!(explained("OFF06"), "past the step's 6 ticks: nothing");
        assert_eq!(explained("KILFF"), "past the step's 6 ticks: nothing");
    }

    #[test]
    fn shaping_commands_explain_their_nibbles() {
        assert_eq!(explained("ARP37"), "arpeggio: note, +3, +7 semitones");
        assert_eq!(explained("RET83"), "every 3 ticks, volume +1/16 each");
        assert_eq!(explained("RET22"), "every 2 ticks, volume -2/16 each");
        assert_eq!(explained("RET02"), "every 2 ticks");
        assert_eq!(explained("RET30"), "once more after 3 ticks");
        assert_eq!(explained("RET07"), "a plain note: 7 ticks is a step");
        assert_eq!(explained("PIT07"), "transpose +7 semitones");
        assert_eq!(explained("PITFF"), "transpose -1 semitone");
    }

    #[test]
    fn sequencer_commands_explain_their_values() {
        assert_eq!(explained("CHA80"), "play 50% of the time, else hold");
        assert_eq!(explained("CHAFF"), "always play");
        assert_eq!(explained("CHA00"), "never play: the track holds");
        assert_eq!(explained("HOP0A"), "then jump this track to step 10");
        assert_eq!(explained("TPO78"), "set the pattern tempo to 120 bpm");
    }

    #[test]
    fn pitch_commands_explain_their_rates() {
        assert_eq!(explained("PSL03"), "glide into the note over 3 ticks");
        assert_eq!(explained("PBN08"), "bend +0.5 semitone a tick");
        assert_eq!(explained("PBNF0"), "bend -1 semitone a tick");
        assert_eq!(explained("PVB48"), "vibrato: every 16 ticks, ±1 semitone");
        assert_eq!(
            explained("PVB32"),
            "vibrato: every 21.33 ticks, ±0.25 semitone"
        );
    }

    #[test]
    fn sound_commands_explain_their_level() {
        assert_eq!(explained("HAR80"), "set the model's harmonics to 50%");
        assert_eq!(explained("CUTFF"), "set the filter cutoff to 100%");
        assert_eq!(explained("AUX00"), "set the aux mix to 0%");
    }
}

//! Step commands (ADR 0023): a three-letter type and a two-hex-digit value
//! a step carries, written `cmd = "ARP37"`. A step has three command
//! columns (ADR 0030), `cmd`, `cmd2` and `cmd3`: [`StepCommands`] holds
//! them and says which of them play. This module is the one table of the
//! types, which kind of step allows each, the parser `song.compile` and
//! the song editor share, and the Step panel's line on what a command's
//! value does. What a command *does* lives in the step player
//! (`pattern_player`).

use crate::audio_engine::SoundControl;
use crate::sample::PlayMode;
use std::fmt;

/// A step command's type. In ADR 0023's order, which [`COMMANDS`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandType {
    Arp,
    Arc,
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
    Pvx,
    Har,
    Tbr,
    Mor,
    Sta,
    Lop,
    Len,
    Deg,
    Sli,
    Ply,
    Cut,
    Res,
    Aux,
    Pan,
    Srv,
    Sdl,
}

/// The `HOP` value that silences a song's track until its row ends,
/// `HOPFF` (ADR 0035, ADR 0036), where any other sends the chain's next
/// phrase to that step.
pub const HOP_STOP: u8 = 0xFF;

/// One step command: its type and its value, `0x00..=0xFF`. A step holds
/// up to three, one per command column ([`StepCommands`]).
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
pub const COMMANDS: [CommandInfo; 29] = {
    use CommandType::*;
    [
        info(Arp, "ARP", NOTE_TIE),
        info(Arc, "ARC", NOTE_TIE),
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
        info(Pvx, "PVX", NOTE_TIE),
        info(Har, "HAR", ALL),
        info(Tbr, "TBR", ALL),
        info(Mor, "MOR", ALL),
        info(Sta, "STA", ALL),
        info(Lop, "LOP", ALL),
        info(Len, "LEN", ALL),
        info(Deg, "DEG", ALL),
        info(Sli, "SLI", ALL),
        info(Ply, "PLY", ALL),
        info(Cut, "CUT", ALL),
        info(Res, "RES", ALL),
        info(Aux, "AUX", ALL),
        info(Pan, "PAN", ALL),
        info(Srv, "SRV", ALL),
        info(Sdl, "SDL", ALL),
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

    /// The type this one counts as when two in one step share it (ADR
    /// 0030): `PVX` is `PVB`'s, since both set the vibrato; every other
    /// type is its own.
    pub fn shared_type(self) -> CommandType {
        match self {
            CommandType::Pvx => CommandType::Pvb,
            other => other,
        }
    }

    /// The sound control a sound command sets (ADR 0024); `None` for the
    /// other types.
    pub fn sound_control(self) -> Option<SoundControl> {
        use CommandType::*;
        Some(match self {
            Har => SoundControl::Harmonics,
            Tbr => SoundControl::Timbre,
            Mor => SoundControl::Morph,
            Sta => SoundControl::Start,
            Lop => SoundControl::LoopStart,
            Len => SoundControl::Length,
            Deg => SoundControl::Degrade,
            Sli => SoundControl::Slice,
            Ply => SoundControl::PlayMode,
            Cut => SoundControl::Cutoff,
            Res => SoundControl::Resonance,
            Aux => SoundControl::Aux,
            Pan => SoundControl::Pan,
            Srv => SoundControl::ReverbSend,
            Sdl => SoundControl::DelaySend,
            Arp | Arc | Ret | Del | Kil | Off | Cha | Hop | Tpo | Pit | Psl | Pbn | Pvb | Pvx => {
                return None;
            }
        })
    }

    /// The highest value the type takes: `PLY`'s is the last play mode
    /// (ADR 0033), every other type's `FF`. A higher one is a compile
    /// error.
    pub fn max_value(self) -> u8 {
        match self {
            CommandType::Ply => (PlayMode::LUA_CONSTS.len() - 1) as u8,
            _ => 0xFF,
        }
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

impl StepCommand {
    /// The command with its value moved by `by`, kept from `0x00` to its
    /// type's [`max_value`](CommandType::max_value).
    #[cfg(desktop)]
    pub fn nudged(self, by: i32) -> Self {
        let max = i32::from(self.kind.max_value());
        Self {
            value: (i32::from(self.value) + by).clamp(0, max) as u8,
            ..self
        }
    }

    /// A command of type `kind` with `value`, lowered to the type's
    /// [`max_value`](CommandType::max_value): the editor keeps a value
    /// when it changes a command's type.
    #[cfg(desktop)]
    pub fn within(kind: CommandType, value: u8) -> Self {
        Self {
            kind,
            value: value.min(kind.max_value()),
        }
    }

    /// Why the command's value is out of its type's range, after the
    /// command (`PLY06: ...`), or `None` when it's in range.
    pub fn value_problem(self) -> Option<String> {
        let max = self.kind.max_value();
        (self.value > max).then(|| {
            format!(
                "{} takes 00 to {max:02X}, one per play mode, not {:02X}",
                self.kind.info().name,
                self.value
            )
        })
    }

    /// Reads `text` as a command in the first command column (`cmd`) of a
    /// step of `kind`: see [`StepCommand::parse_in`].
    #[cfg(test)]
    pub fn parse(text: &str, kind: StepKind) -> Result<Self, String> {
        Self::parse_in(text, kind, 0)
    }

    /// Reads `text` as a command in command column `column` (0 to 2) of a
    /// step of `kind`: three upper-case letters naming a type that `kind`
    /// allows, then two upper-case hex digits. A value that does nothing is
    /// fine (ADR 0023). The error names the column's key and reads after
    /// "track 'x': step n: ".
    pub fn parse_in(text: &str, kind: StepKind, column: usize) -> Result<Self, String> {
        let key = COLUMN_KEYS[column];
        let well_formed = text.len() == 5
            && text.bytes().take(3).all(|b| b.is_ascii_uppercase())
            && text
                .bytes()
                .skip(3)
                .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'));
        if !well_formed {
            return Err(format!(
                "{key} \"{text}\" must be a type and two hex digits, like \"KIL03\""
            ));
        }
        let (name, value) = text.split_at(3);
        let Some(info) = COMMANDS.iter().find(|c| c.name == name) else {
            return Err(format!("{key} \"{text}\": there is no step command {name}"));
        };
        if !info.kind.allowed_on(kind) {
            return Err(format!(
                "{key} \"{text}\": {name} isn't allowed on a {kind}"
            ));
        }
        let value = u8::from_str_radix(value, 16).expect("checked: two hex digits");
        let cmd = Self {
            kind: info.kind,
            value,
        };
        match cmd.value_problem() {
            Some(problem) => Err(format!("{key} \"{text}\": {problem}")),
            None => Ok(cmd),
        }
    }
}

/// How many command columns a step has (ADR 0030).
pub const COLUMNS: usize = 3;

/// The key each command column is written under in a song file.
pub const COLUMN_KEYS: [&str; COLUMNS] = ["cmd", "cmd2", "cmd3"];

/// A step's step commands, one per command column, left to right; any
/// column may be empty (ADR 0030). Of two commands that count as the same
/// type ([`CommandType::shared_type`]) the rightmost plays and the other is
/// shadowed; commands of different types all play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StepCommands(pub [Option<StepCommand>; COLUMNS]);

impl StepCommands {
    /// No command in any column.
    pub const NONE: Self = Self([None; COLUMNS]);

    /// `cmd` alone in the first column, the ADR 0023 step.
    #[cfg(test)]
    pub const fn one(cmd: Option<StepCommand>) -> Self {
        Self([cmd, None, None])
    }

    /// The command in column `column`, shadowed or not.
    #[cfg(desktop)]
    pub fn column(&self, column: usize) -> Option<StepCommand> {
        self.0[column]
    }

    /// These commands with column `column` holding `cmd`.
    pub fn with_column(mut self, column: usize, cmd: Option<StepCommand>) -> Self {
        self.0[column] = cmd;
        self
    }

    /// No column holds a command.
    #[cfg(desktop)]
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// The command of `kind`'s type that plays: the rightmost that counts
    /// as the same type (`get(Pvb)` may be a `PVX`).
    pub fn get(&self, kind: CommandType) -> Option<StepCommand> {
        self.0
            .iter()
            .rev()
            .flatten()
            .find(|c| c.kind.shared_type() == kind.shared_type())
            .copied()
    }

    /// Whether the command in `column` loses to one of the same type to
    /// its right, so it doesn't play.
    pub fn shadowed(&self, column: usize) -> bool {
        let Some(cmd) = self.0[column] else {
            return false;
        };
        self.0[column + 1..]
            .iter()
            .flatten()
            .any(|c| c.kind.shared_type() == cmd.kind.shared_type())
    }

    /// The commands that play, left to right.
    pub fn playing(&self) -> impl Iterator<Item = StepCommand> + '_ {
        (0..COLUMNS)
            .filter(|&i| !self.shadowed(i))
            .filter_map(|i| self.0[i])
    }

    /// The commands, column by column with their keys, for writing.
    #[cfg(desktop)]
    pub fn keyed(&self) -> impl Iterator<Item = (&'static str, StepCommand)> + '_ {
        COLUMN_KEYS
            .iter()
            .zip(self.0)
            .filter_map(|(&key, cmd)| Some((key, cmd?)))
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
            Pvb | Pvx => x == 0 || y == 0,
            _ => false,
        };
        if nothing {
            return "does nothing".into();
        }
        match self.kind {
            Arp => format!("arpeggio: note, +{x}, +{y} semitones"),
            Arc => {
                let shape = ArpShape::from_arc(v);
                let way = match shape.direction {
                    ArpDirection::Up => "up",
                    ArpDirection::Down => "down",
                    ArpDirection::UpDown => "up and down",
                };
                let range = match shape.octaves {
                    0 => String::new(),
                    1 => " over +1 octave".into(),
                    n => format!(" over +{n} octaves"),
                };
                let rate = match shape.rate {
                    1 => "1 tick".to_string(),
                    n => format!("{n} ticks"),
                };
                format!("arpeggio {way}{range}, {rate} a note")
            }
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
            Hop if v == HOP_STOP => "then rest until the row ends".into(),
            Hop => format!("then play the next phrase from its step {v}"),
            Tpo => format!("set the song tempo to {v} bpm"),
            Pit => format!("transpose {}", semitones(f32::from(v as i8))),
            Psl => format!("glide into the note over {}", ticks(v)),
            Pbn => format!("bend {:+} semitone a tick", f32::from(v as i8) / 16.0),
            Pvb | Pvx => {
                let times = if self.kind == Pvx { PVX_TIMES } else { 1.0 };
                format!(
                    "vibrato: every {} ticks, ±{} semitone",
                    round2(64.0 / f32::from(x) / times),
                    round2(f32::from(y) / 8.0 * times)
                )
            }
            Har => level("the model's harmonics"),
            Tbr => level("the model's timbre"),
            Mor => level("the model's morph"),
            Sta => level("the sample's start"),
            Lop => level("the sample's loop start"),
            Len => level("the sample's length"),
            Deg => level("the sample's degrade"),
            Sli => format!("cue slice {v}, which {} picks", slice_note(v)),
            Ply => match PlayMode::from_lua_value(i32::from(v)) {
                Some(mode) => format!("play {}", mode.describe()),
                None => "there is no such play mode".into(),
            },
            Cut => level("the filter cutoff"),
            Res => level("the filter resonance"),
            Aux => level("the aux mix"),
            Pan => match SoundControl::Pan.value_of_byte(v) {
                0.0 => "pan to the centre".into(),
                p if p < 0.0 => format!("pan {}% left", (-p * 100.0).round()),
                p => format!("pan {}% right", (p * 100.0).round()),
            },
            Srv => level("the reverb send"),
            Sdl => level("the delay send"),
        }
    }
}

/// The note that picks slice `slice` of a sliced sample, by name: slice 0
/// is C0's.
#[cfg(any(desktop, test))]
fn slice_note(slice: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let midi = crate::sample::SLICE_BASE_NOTE + i32::from(slice);
    format!("{}{}", NAMES[midi.rem_euclid(12) as usize], midi / 12 - 1)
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

/// The error for a command column `key` (`cmd`, `cmd2`, `cmd3`) that
/// isn't a string; `got` is its type's name.
pub fn non_string_error(key: &str, got: &str) -> String {
    format!("{key} must be a string like \"KIL03\", got a {got}")
}

/// How much faster and deeper `PVX` swings than `PVB` with the same
/// digits (ADR 0030).
pub const PVX_TIMES: f32 = 4.0;

/// Which way an arpeggio walks its notes (`ARC`'s x, ADR 0030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArpDirection {
    #[default]
    Up,
    Down,
    UpDown,
}

/// How an `ARP` plays, as an `ARC` sets it: `ARC00`, the default, is the
/// plain `ARP` (up, its three notes, a tick each).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArpShape {
    pub direction: ArpDirection,
    /// The octaves above the first three notes it climbs, 0 to 5.
    pub octaves: u8,
    /// Ticks per arpeggio note, at least 1.
    pub rate: u8,
}

impl Default for ArpShape {
    fn default() -> Self {
        Self::from_arc(0)
    }
}

impl ArpShape {
    /// The shape `ARCxy` sets: x 0 up, 1 down, 2 up and down; 3–5, 6–8,
    /// 9–B and C–E the same over 1 to 4 more octaves; F up over 5. y is
    /// the ticks per note, 0 meaning 1.
    pub fn from_arc(value: u8) -> Self {
        let (x, y) = (value >> 4, value & 0xF);
        let (direction, octaves) = if x == 0xF {
            (ArpDirection::Up, 5)
        } else {
            let direction = match x % 3 {
                0 => ArpDirection::Up,
                1 => ArpDirection::Down,
                _ => ArpDirection::UpDown,
            };
            (direction, x / 3)
        };
        Self {
            direction,
            octaves,
            rate: y.max(1),
        }
    }

    /// The semitones above the base the arpeggio's `nth` note (from 0)
    /// sounds, for an `ARPxy` of `offsets` `[0, x, y]`. Over n more
    /// octaves it plays the three, then the three an octave up, up to n
    /// octaves, then repeats or turns; up and down doesn't play the top
    /// or bottom twice.
    pub fn offset(&self, offsets: [u8; 3], nth: u32) -> u8 {
        let len = 3 * (u32::from(self.octaves) + 1);
        let at = match self.direction {
            ArpDirection::Up => nth % len,
            ArpDirection::Down => len - 1 - nth % len,
            ArpDirection::UpDown => {
                let period = 2 * (len - 1);
                let j = nth % period;
                if j < len { j } else { period - j }
            }
        };
        offsets[(at % 3) as usize] + 12 * (at / 3) as u8
    }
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
        assert_eq!(rest(None, -1), Some(Sdl));
        assert_eq!(rest(Some(Kil), 1), Some(Hop), "OFF isn't on a rest");
        assert_eq!(rest(Some(Aux), 1), Some(Pan));
        assert_eq!(rest(Some(Pan), 1), Some(Srv));
        assert_eq!(rest(Some(Sdl), 1), Some(Del));
        assert_eq!(rest(Some(Del), -2), Some(Srv));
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
        assert_eq!(
            explained("HOP0A"),
            "then play the next phrase from its step 10"
        );
        assert_eq!(explained("HOPFF"), "then rest until the row ends");
        assert_eq!(explained("TPO78"), "set the song tempo to 120 bpm");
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
        assert_eq!(explained("PAN80"), "pan to the centre");
        assert_eq!(explained("PAN00"), "pan 100% left");
        assert_eq!(explained("PAN40"), "pan 50% left");
        assert_eq!(explained("PANC0"), "pan 50% right");
        assert_eq!(explained("PANFF"), "pan 100% right");
        assert_eq!(explained("SRV80"), "set the reverb send to 50%");
        assert_eq!(explained("SDLFF"), "set the delay send to 100%");
        assert_eq!(explained("SDL00"), "set the delay send to 0%");
    }

    #[test]
    fn the_send_commands_set_the_voices_send_levels_on_any_step() {
        for kind in [StepKind::Note, StepKind::Tie, StepKind::Rest] {
            let srv = StepCommand::parse("SRV40", kind).unwrap();
            assert_eq!(srv.kind.sound_control(), Some(SoundControl::ReverbSend));
            let sdl = StepCommand::parse("SDLC0", kind).unwrap();
            assert_eq!(sdl.kind.sound_control(), Some(SoundControl::DelaySend));
            assert_eq!(sdl.to_string(), "SDLC0");
        }
    }

    #[test]
    fn the_sample_commands_set_a_sample_parts_controls_on_any_step() {
        for (text, control) in [
            ("STA40", SoundControl::Start),
            ("LOP80", SoundControl::LoopStart),
            ("LENC0", SoundControl::Length),
            ("DEGFF", SoundControl::Degrade),
            ("SLI03", SoundControl::Slice),
            ("PLY02", SoundControl::PlayMode),
        ] {
            for kind in [StepKind::Note, StepKind::Tie, StepKind::Rest] {
                let cmd = StepCommand::parse(text, kind).unwrap();
                assert_eq!(cmd.kind.sound_control(), Some(control), "{text}");
                assert_eq!(cmd.to_string(), text);
            }
        }
    }

    #[test]
    fn a_ply_past_the_last_play_mode_is_refused() {
        assert!(StepCommand::parse("PLY05", StepKind::Note).is_ok());
        assert_eq!(
            StepCommand::parse_in("PLY06", StepKind::Tie, 1).unwrap_err(),
            "cmd2 \"PLY06\": PLY takes 00 to 05, one per play mode, not 06"
        );
        assert!(StepCommand::parse("STAFF", StepKind::Note).is_ok());
        assert!(StepCommand::parse("SLIFF", StepKind::Note).is_ok());
    }

    #[test]
    fn a_ply_value_stays_a_play_mode_in_the_editor() {
        let ply = StepCommand::parse("PLY04", StepKind::Note).unwrap();
        assert_eq!(ply.nudged(16).to_string(), "PLY05");
        assert_eq!(
            StepCommand::within(CommandType::Ply, 0x80).to_string(),
            "PLY05"
        );
        assert_eq!(
            StepCommand::within(CommandType::Sta, 0x80).to_string(),
            "STA80"
        );
    }

    #[test]
    fn sample_commands_explain_themselves() {
        assert_eq!(explained("STA80"), "set the sample's start to 50%");
        assert_eq!(explained("LOP00"), "set the sample's loop start to 0%");
        assert_eq!(explained("LENFF"), "set the sample's length to 100%");
        assert_eq!(explained("DEG80"), "set the sample's degrade to 50%");
        assert_eq!(explained("SLI00"), "cue slice 0, which C0 picks");
        assert_eq!(explained("SLI0D"), "cue slice 13, which C#1 picks");
        assert_eq!(explained("PLY00"), "play forward, once");
        assert_eq!(explained("PLY05"), "play reverse ping-pong");
    }

    fn commands(texts: [Option<&str>; COLUMNS]) -> StepCommands {
        StepCommands(texts.map(|t| t.map(|t| StepCommand::parse(t, StepKind::Note).unwrap())))
    }

    #[test]
    fn the_rightmost_of_two_same_type_commands_plays() {
        let cmds = commands([Some("TBR20"), Some("ARP37"), Some("TBR80")]);
        assert_eq!(cmds.get(CommandType::Tbr).unwrap().value, 0x80);
        assert!(cmds.shadowed(0));
        assert!(!cmds.shadowed(1) && !cmds.shadowed(2));
        let playing: Vec<String> = cmds.playing().map(|c| c.to_string()).collect();
        assert_eq!(playing, ["ARP37", "TBR80"]);
    }

    #[test]
    fn pvb_and_pvx_count_as_one_type() {
        let cmds = commands([Some("PVX42"), None, Some("PVB84")]);
        assert_eq!(cmds.get(CommandType::Pvx).unwrap().to_string(), "PVB84");
        assert!(cmds.shadowed(0));
        let cmds = commands([Some("PVB84"), Some("PVX42"), None]);
        assert_eq!(cmds.get(CommandType::Pvb).unwrap().to_string(), "PVX42");
    }

    #[test]
    fn a_bad_command_names_its_column() {
        assert_eq!(
            StepCommand::parse_in("KIL3", StepKind::Note, 1).unwrap_err(),
            "cmd2 \"KIL3\" must be a type and two hex digits, like \"KIL03\""
        );
        assert_eq!(
            StepCommand::parse_in("ARC12", StepKind::Rest, 2).unwrap_err(),
            "cmd3 \"ARC12\": ARC isn't allowed on a rest"
        );
        assert!(StepCommand::parse_in("PVX42", StepKind::Tie, 2).is_ok());
        assert!(StepCommand::parse_in("PVX42", StepKind::Rest, 0).is_err());
    }

    /// The first `n` offsets an `ARP37` plays with `ARC` value `arc`.
    fn arp(arc: u8, n: u32) -> Vec<u8> {
        let shape = ArpShape::from_arc(arc);
        (0..n).map(|i| shape.offset([0, 3, 7], i)).collect()
    }

    #[test]
    fn arc_walks_the_arpeggio_each_way() {
        assert_eq!(arp(0x00, 7), [0, 3, 7, 0, 3, 7, 0]);
        assert_eq!(arp(0x10, 7), [7, 3, 0, 7, 3, 0, 7]);
        assert_eq!(arp(0x20, 7), [0, 3, 7, 3, 0, 3, 7]);
        assert_eq!(arp(0x30, 7), [0, 3, 7, 12, 15, 19, 0]);
        assert_eq!(arp(0x40, 7), [19, 15, 12, 7, 3, 0, 19]);
        assert_eq!(arp(0x50, 11), [0, 3, 7, 12, 15, 19, 15, 12, 7, 3, 0]);
        assert_eq!(arp(0xF0, 1), [0]);
        assert_eq!(ArpShape::from_arc(0xF0).octaves, 5);
        assert_eq!(ArpShape::from_arc(0xE0).octaves, 4);
        assert_eq!(ArpShape::from_arc(0xE0).direction, ArpDirection::UpDown);
    }

    #[test]
    fn arc_y_is_the_ticks_a_note() {
        assert_eq!(ArpShape::from_arc(0x00).rate, 1);
        assert_eq!(ArpShape::from_arc(0x02).rate, 2);
        assert_eq!(ArpShape::from_arc(0x00), ArpShape::default());
    }

    #[test]
    fn arc_and_pvx_explain_themselves() {
        assert_eq!(explained("ARC00"), "arpeggio up, 1 tick a note");
        assert_eq!(
            explained("ARC52"),
            "arpeggio up and down over +1 octave, 2 ticks a note"
        );
        assert_eq!(
            explained("ARCF3"),
            "arpeggio up over +5 octaves, 3 ticks a note"
        );
        assert_eq!(explained("PVX48"), "vibrato: every 4 ticks, ±4 semitone");
        assert_eq!(explained("PVX40"), "does nothing");
    }
}

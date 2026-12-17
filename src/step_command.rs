//! Step commands (ADR 0023): a three-letter type and a two-hex-digit value
//! a step carries, written `cmd = "ARP37"`. This module is the one table
//! of them: the types, which kind of step allows each, the parser
//! `pattern.compile` and the pattern editor share, and each type's help
//! line. What a command *does* lives in the pattern player.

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
    pub on_note: bool,
    pub on_tie: bool,
    pub on_rest: bool,
    /// One line for the pattern editor's Step panel: what the value does.
    #[cfg_attr(
        not(any(desktop, test)),
        expect(dead_code, reason = "only the desktop pattern editor shows it")
    )]
    pub help: &'static str,
}

const fn info(
    kind: CommandType,
    name: &'static str,
    [on_note, on_tie, on_rest]: [bool; 3],
    help: &'static str,
) -> CommandInfo {
    CommandInfo {
        kind,
        name,
        on_note,
        on_tie,
        on_rest,
        help,
    }
}

/// Allowed on a note, a tie, a rest.
const ALL: [bool; 3] = [true, true, true];
const NOTE_TIE: [bool; 3] = [true, true, false];
const NOTE: [bool; 3] = [true, false, false];

/// Every step command type, in [`CommandType`]'s order (ADR 0023's): the
/// order the editor cycles through them.
pub const COMMANDS: [CommandInfo; 18] = {
    use CommandType::*;
    [
        info(Arp, "ARP", NOTE_TIE, "arpeggio: note, +x, +y semitones"),
        info(Ret, "RET", NOTE, "retrigger every y ticks, x: volume"),
        info(Del, "DEL", ALL, "delay the step by xx ticks"),
        info(Kil, "KIL", ALL, "stop the voice dead after xx ticks"),
        info(Off, "OFF", NOTE_TIE, "release the voice after xx ticks"),
        info(Cha, "CHA", NOTE, "play with chance xx/FF, else hold"),
        info(Hop, "HOP", ALL, "then jump this track to step xx"),
        info(Tpo, "TPO", ALL, "set the pattern tempo to xx bpm"),
        info(Pit, "PIT", NOTE, "transpose by xx semitones, signed"),
        info(Psl, "PSL", NOTE, "glide into the note over xx ticks"),
        info(Pbn, "PBN", NOTE_TIE, "bend xx/16 semitone a tick, signed"),
        info(Pvb, "PVB", NOTE_TIE, "vibrato: 64/x ticks, y/8 semitone"),
        info(Har, "HAR", ALL, "set the model's harmonics to xx"),
        info(Tbr, "TBR", ALL, "set the model's timbre to xx"),
        info(Mor, "MOR", ALL, "set the model's morph to xx"),
        info(Cut, "CUT", ALL, "set the filter cutoff to xx"),
        info(Res, "RES", ALL, "set the filter resonance to xx"),
        info(Aux, "AUX", ALL, "set the aux mix to xx"),
    ]
};

impl CommandType {
    /// The type's row of [`COMMANDS`].
    pub fn info(self) -> &'static CommandInfo {
        &COMMANDS[self as usize]
    }

    /// Whether a step of `kind` may carry this type (ADR 0023's table).
    pub fn allowed_on(self, kind: StepKind) -> bool {
        let info = self.info();
        match kind {
            StepKind::Note => info.on_note,
            StepKind::Tie => info.on_tie,
            StepKind::Rest => info.on_rest,
        }
    }

    /// The type's help line for the Step panel.
    #[cfg_attr(
        not(any(desktop, test)),
        expect(dead_code, reason = "only the desktop pattern editor shows it")
    )]
    pub fn help(self) -> &'static str {
        self.info().help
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
pub fn not_a_string(got: &str) -> String {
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

    #[test]
    fn every_type_has_a_one_line_help() {
        for info in COMMANDS {
            assert!(
                !info.kind.help().is_empty() && !info.kind.help().contains('\n'),
                "{}: {:?}",
                info.name,
                info.help
            );
        }
    }
}

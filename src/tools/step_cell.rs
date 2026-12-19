//! A **step cell**, as the phrase screen shows and edits it: the note,
//! the step volume and the command column (`C-4 │ 80 / KIL03`), the parts
//! of it the cursor can be on ([`CursorPart`]), how typing in the command
//! column narrows and writes a step command, and where the beat lines
//! fall ([`on_beat`]). The tab keeps its own cursor and document; this
//! module holds what a cell looks like and how its typing reads.

use super::step_doc::{self, Step};
use crate::step_command::CommandType;
use crate::tools::theme;
use sola_raylib::prelude::*;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// A cell's width: the note, the volume and the command column side by
/// side.
pub(super) const CELL_W: f32 = 176.0;

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
}

/// The parts of a grid cell the cursor can be on, left to right: each
/// track has four, the note, the volume, and the command column's type
/// and value (`C-4 │ 80 / KIL03`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CursorPart {
    Note,
    Volume,
    CommandType,
    CommandValue,
}

impl CursorPart {
    /// Whether it's one of the command column's parts.
    pub(super) fn is_command(self) -> bool {
        matches!(self, CursorPart::CommandType | CursorPart::CommandValue)
    }
}

/// Where a cell's volume part starts, right of the note.
pub(super) const VOLUME_PART_X: f32 = 56.0;
/// Where a cell's volume is written, inside its volume part.
pub(super) const VOLUME_X: f32 = 60.0;
/// Where the command column's type part starts, right of the volume.
pub(super) const COMMAND_PART_X: f32 = 100.0;
/// Where a command's type is written.
pub(super) const COMMAND_X: f32 = COMMAND_PART_X + 4.0;
/// Where the command value part starts, right of the type.
pub(super) const COMMAND_VALUE_PART_X: f32 = 142.0;
/// Where a command's value is written.
pub(super) const COMMAND_VALUE_X: f32 = COMMAND_VALUE_PART_X + 4.0;

/// Where each part of a cell starts, left to right; the last runs to the
/// cell's right edge.
pub(super) const PART_XS: [(CursorPart, f32); 4] = [
    (CursorPart::Note, 0.0),
    (CursorPart::Volume, VOLUME_PART_X),
    (CursorPart::CommandType, COMMAND_PART_X),
    (CursorPart::CommandValue, COMMAND_VALUE_PART_X),
];

/// The part of `cell` at `at`: the note, the volume, then the command's
/// type and value, side by side.
pub(super) fn part_at(cell: Rectangle, at: Vector2) -> CursorPart {
    let x = at.x - cell.x;
    PART_XS
        .into_iter()
        .rev()
        .find(|&(_, from)| x >= from)
        .map_or(CursorPart::Note, |(part, _)| part)
}

/// Where `part` of `cell` sits: the cursor draws around it.
pub(super) fn part_rect(cell: Rectangle, part: CursorPart) -> Rectangle {
    let at = PART_XS.iter().position(|&(p, _)| p == part).unwrap_or(0);
    let from = PART_XS[at].1;
    let to = PART_XS.get(at + 1).map_or(cell.width, |&(_, x)| x);
    Rectangle::new(cell.x + from, cell.y, to - from, cell.height)
}

/// The toast for a command value edit on a step without a command.
pub(super) const NO_COMMAND: &str = "no command here: pick its type first";

/// What a grid cell shows in its command column ([`grid_command`]).
pub(super) struct GridCommand {
    pub(super) kind: String,
    pub(super) value: String,
    /// The part being typed in, drawn in the accent colour.
    pub(super) typing: Option<CursorPart>,
}

/// A note as the grid shows it: three characters, a natural with a dash
/// (`C-4`), a sharp with its `#` (`C#4`).
pub(super) fn grid_note(midi: i32) -> String {
    let name = step_doc::note_name(midi);
    if name.as_bytes().get(1) == Some(&b'#') {
        name
    } else {
        format!("{}-{}", &name[..1], &name[1..])
    }
}

/// A step's volume as the grid's volume column shows it: `80` for 0.8.
/// A bare note shows `100`, the instrument's level it plays at (ADR 0020); a
/// bare tie (and a rest) `--`.
pub(super) fn grid_volume(step: Step) -> String {
    match step.plays_volume() {
        Some(v) => format!("{:.0}", (v * 100.0).clamp(0.0, 100.0)),
        None => "--".into(),
    }
}

/// One cell: the note, the volume (or the volume being typed there,
/// `typed`), then the command column, `command`, as its type and value.
pub(super) fn draw_step(
    d: &mut RaylibDrawHandle,
    font: &Font,
    step: Step,
    typed: Option<&str>,
    command: &GridCommand,
    r: Rectangle,
) {
    let note_x = r.x + 8.0;
    let mid_y = r.y + r.height / 2.0;
    let ink = |part| {
        if command.typing == Some(part) {
            theme::ACCENT
        } else if step.cmd().is_some() {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        }
    };
    for (s, x, part) in [
        (&command.kind, COMMAND_X, CursorPart::CommandType),
        (&command.value, COMMAND_VALUE_X, CursorPart::CommandValue),
    ] {
        text(d, font, s, r.x + x, r.y, ink(part));
    }
    let draw_volume = |d: &mut RaylibDrawHandle| {
        let (volume, color) = match typed {
            Some(typed) => (typed.to_string(), theme::ACCENT),
            None => (grid_volume(step), theme::TEXT_DIM),
        };
        text(d, font, &volume, r.x + VOLUME_X, r.y, color);
    };
    match step {
        Step::Note { midi, .. } => {
            text(d, font, &grid_note(midi), note_x, r.y, theme::TEXT);
            draw_volume(d);
        }
        // A dim `···`.
        Step::Rest { .. } => {
            for i in 0..3 {
                d.draw_rectangle_rec(
                    Rectangle::new(note_x + 4.0 + i as f32 * 10.0, mid_y, 2.0, 2.0),
                    theme::TEXT_MUTED,
                );
            }
        }
        // A `│` through the cell: the note before holds.
        Step::Tie { .. } => {
            d.draw_line_ex(
                Vector2::new(note_x + 16.0, r.y),
                Vector2::new(note_x + 16.0, r.y + r.height),
                2.0,
                theme::TEXT_DIM,
            );
            draw_volume(d);
        }
    }
}

/// The digit keys, top row and keypad, by the digit they type.
pub(super) const DIGIT_KEYS: [(KeyboardKey, u8); 20] = [
    (KeyboardKey::KEY_ZERO, 0),
    (KeyboardKey::KEY_ONE, 1),
    (KeyboardKey::KEY_TWO, 2),
    (KeyboardKey::KEY_THREE, 3),
    (KeyboardKey::KEY_FOUR, 4),
    (KeyboardKey::KEY_FIVE, 5),
    (KeyboardKey::KEY_SIX, 6),
    (KeyboardKey::KEY_SEVEN, 7),
    (KeyboardKey::KEY_EIGHT, 8),
    (KeyboardKey::KEY_NINE, 9),
    (KeyboardKey::KEY_KP_0, 0),
    (KeyboardKey::KEY_KP_1, 1),
    (KeyboardKey::KEY_KP_2, 2),
    (KeyboardKey::KEY_KP_3, 3),
    (KeyboardKey::KEY_KP_4, 4),
    (KeyboardKey::KEY_KP_5, 5),
    (KeyboardKey::KEY_KP_6, 6),
    (KeyboardKey::KEY_KP_7, 7),
    (KeyboardKey::KEY_KP_8, 8),
    (KeyboardKey::KEY_KP_9, 9),
];

/// The key of upper-case ASCII letter `letter`.
pub(super) fn letter_key(letter: u8) -> KeyboardKey {
    use KeyboardKey::*;
    const LETTERS: [KeyboardKey; 26] = [
        KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L, KEY_M,
        KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y, KEY_Z,
    ];
    LETTERS[usize::from(letter - b'A')]
}

/// What cell `step` shows in its command column: the command, what's
/// typed over it on the cursor part (`typed`, the type's letters or the
/// value's hex digits), or dashes for none.
pub(super) fn grid_command(step: Step, typed: Option<(CursorPart, &str)>) -> GridCommand {
    let mut shown = match step.cmd() {
        Some(cmd) => GridCommand {
            kind: cmd.kind.info().name.into(),
            value: format!("{:02X}", cmd.value),
            typing: None,
        },
        None => GridCommand {
            kind: "---".into(),
            value: "--".into(),
            typing: None,
        },
    };
    match typed {
        Some((CursorPart::CommandType, typed)) => {
            shown.kind = format!("{typed:_<3}");
            shown.typing = Some(CursorPart::CommandType);
        }
        Some((CursorPart::CommandValue, typed)) => {
            shown.value = format!("{typed:_<2}");
            shown.typing = Some(CursorPart::CommandValue);
        }
        _ => {}
    }
    shown
}

/// What a letter typed on the command type part does.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Letter {
    /// More than one type is left: the letters typed so far.
    Narrowed(String),
    /// One type is left: write it.
    Picked(CommandType),
    /// No type the step allows starts so: the toast.
    Refused(String),
}

/// Letter `letter` typed after `typed` on the command type part of
/// `step`: it narrows the command types the step allows.
pub(super) fn type_letter(typed: Option<&str>, step: Step, letter: u8) -> Letter {
    let typed = format!("{}{}", typed.unwrap_or_default(), char::from(letter));
    let choices: Vec<CommandType> = CommandType::matching(&typed, step.kind()).collect();
    match choices[..] {
        [] => Letter::Refused(format!(
            "no command starting {typed} goes on a {}",
            step.kind()
        )),
        [one] => Letter::Picked(one),
        _ => Letter::Narrowed(typed),
    }
}

/// The command types the letters `typed` leave for `step`, in the order
/// `Ctrl+Up` cycles them.
pub(super) fn typed_types(typed: &str, step: Step) -> Vec<CommandType> {
    CommandType::matching(typed, step.kind()).collect()
}

/// The step panel's two lines about a step's command: the command, then
/// its help; while letters are `typed` on its type part, the types they
/// leave, then what `Enter` picks. `step` is `None` where there is no
/// step, which `missing` explains.
pub(super) fn command_lines(step: Option<Step>, typed: Option<&str>, missing: &str) -> [String; 2] {
    if let (Some(step), Some(typed)) = (step, typed) {
        let names: Vec<&str> = typed_types(typed, step)
            .into_iter()
            .map(|t| t.info().name)
            .collect();
        let first = names.first().copied().unwrap_or("-");
        return [
            format!("{typed}: {}", names.join(" ")),
            format!("enter: {first}"),
        ];
    }
    match step.map(|s| s.cmd()) {
        None => ["cmd --".into(), missing.into()],
        Some(Some(cmd)) => [format!("cmd {cmd}"), cmd.explain()],
        Some(None) => ["cmd --".into(), "type a letter, or ctrl+up/down".into()],
    }
}

/// Whether step `row` starts a beat at `steps_per_beat` steps a beat: a
/// beat line falls inside the row. With a fractional `steps_per_beat`
/// beats fall on uneven rows (2.5: rows 0, 2, 5, 7, 10).
pub(super) fn on_beat(row: usize, steps_per_beat: f32) -> bool {
    if steps_per_beat <= 0.0 {
        return false;
    }
    let beat = (row as f32 / steps_per_beat - 1e-4).ceil();
    beat * steps_per_beat < row as f32 + 1.0 - 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step_command::StepCommand;

    #[test]
    fn beat_lines_follow_steps_per_beat() {
        let beats = |spb| (0..12).filter(|&r| on_beat(r, spb)).collect::<Vec<_>>();
        assert_eq!(beats(4.0), [0, 4, 8]);
        assert_eq!(beats(3.0), [0, 3, 6, 9]);
        assert_eq!(beats(2.5), [0, 2, 5, 7, 10]);
        assert_eq!(beats(0.5), (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn the_grid_writes_naturals_with_a_dash_and_sharps_with_a_hash() {
        assert_eq!(grid_note(60), "C-4");
        assert_eq!(grid_note(61), "C#4");
        assert_eq!(grid_note(69), "A-4");
        assert_eq!(grid_note(35), "B-1");
    }

    fn text_width(s: &str) -> f32 {
        crate::font::bundled_for_measuring()
            .measure_text(s, SMALL, 0.0)
            .x
    }

    #[test]
    fn a_cells_note_volume_and_command_fit_side_by_side() {
        assert!(8.0 + text_width("C#4") <= VOLUME_PART_X);
        assert!(VOLUME_X + text_width("100") <= COMMAND_PART_X);
        assert!(COMMAND_X + text_width("ARP") <= COMMAND_VALUE_PART_X);
        assert!(COMMAND_VALUE_X + text_width("37") <= CELL_W);
    }

    #[test]
    fn the_volume_column_shows_hundredths_or_dashes() {
        let tie = |volume| Step::Tie { cmd: None, volume };
        assert_eq!(grid_volume(Step::note(60, 0.8)), "80");
        assert_eq!(grid_volume(Step::note(60, 0.05)), "5");
        assert_eq!(grid_volume(tie(Some(1.0))), "100");
        // A bare note plays at 1, its instrument's level; a bare tie follows
        // the note it holds.
        assert_eq!(grid_volume(Step::note(60, 1.0)), "100");
        assert_eq!(grid_volume(Step::TIE), "--");
    }

    #[test]
    fn letters_narrow_the_commands_a_step_allows_until_one_is_left() {
        let note = Step::note(60, 1.0);
        assert_eq!(type_letter(None, note, b'P'), Letter::Narrowed("P".into()));
        assert_eq!(
            type_letter(Some("P"), note, b'S'),
            Letter::Picked(CommandType::Psl)
        );
        assert_eq!(
            type_letter(None, Step::REST, b'Q'),
            Letter::Refused("no command starting Q goes on a rest".into())
        );
    }

    #[test]
    fn a_typed_command_shows_over_the_cells_command() {
        let step = Step::note(60, 1.0)
            .with_cmd(Some(StepCommand {
                kind: CommandType::Psl,
                value: 0x2a,
            }))
            .unwrap();
        let shown = grid_command(step, None);
        assert_eq!((shown.kind.as_str(), shown.value.as_str()), ("PSL", "2A"));
        let shown = grid_command(step, Some((CursorPart::CommandValue, "7")));
        assert_eq!(shown.value, "7_");
        assert_eq!(shown.typing, Some(CursorPart::CommandValue));
        let shown = grid_command(Step::REST, None);
        assert_eq!((shown.kind.as_str(), shown.value.as_str()), ("---", "--"));
    }
}

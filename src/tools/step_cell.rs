//! A **step cell**, as the phrase screen shows and edits it: the note,
//! the step volume and the three command columns (`C-4 │ 80 / KIL03
//! ARP37 ---`, ADR 0030), the parts of it the cursor can be on
//! ([`CursorPart`]), how typing in a command column narrows and writes a
//! step command, and where the beat lines fall ([`on_beat`]). The tab
//! keeps its own cursor and document; this module holds what a cell looks
//! like and how its typing reads.

use super::step_doc::{self, Step};
use crate::step_command::{COLUMN_KEYS, COLUMNS, CommandType, StepCommand};
use crate::tools::theme;
use sola_raylib::prelude::*;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// A cell's width: the note, the volume and the three command columns
/// side by side.
pub(super) const CELL_W: f32 = COMMAND_PART_X + COLUMNS as f32 * COLUMN_W;

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
}

/// The parts of a grid cell the cursor can be on, left to right: the
/// note, the volume, and each command column's type and value, the
/// column (0 to 2) in each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CursorPart {
    Note,
    Volume,
    CommandType(usize),
    CommandValue(usize),
}

impl CursorPart {
    /// The command column it's a part of, if it's one.
    pub(super) fn column(self) -> Option<usize> {
        match self {
            CursorPart::CommandType(c) | CursorPart::CommandValue(c) => Some(c),
            CursorPart::Note | CursorPart::Volume => None,
        }
    }

    /// Every part, left to right: the order Left/Right steps through.
    pub(super) const ALL: [CursorPart; 2 + 2 * COLUMNS] = [
        CursorPart::Note,
        CursorPart::Volume,
        CursorPart::CommandType(0),
        CursorPart::CommandValue(0),
        CursorPart::CommandType(1),
        CursorPart::CommandValue(1),
        CursorPart::CommandType(2),
        CursorPart::CommandValue(2),
    ];
}

/// Where a cell's volume part starts, right of the note.
pub(super) const VOLUME_PART_X: f32 = 56.0;
/// Where a cell's volume is written, inside its volume part.
pub(super) const VOLUME_X: f32 = 60.0;
/// Where the first command column's type part starts, right of the
/// volume.
pub(super) const COMMAND_PART_X: f32 = 100.0;
/// Where a command's type is written, inside its type part.
pub(super) const COMMAND_X: f32 = 4.0;
/// Where a command column's value part starts, right of its type part.
pub(super) const COMMAND_VALUE_PART_X: f32 = 42.0;
/// Where a command's value is written, inside the column.
pub(super) const COMMAND_VALUE_X: f32 = COMMAND_VALUE_PART_X + 4.0;
/// A command column's width, type and value.
pub(super) const COLUMN_W: f32 = 76.0;

/// Where command column `column` starts in a cell.
pub(super) const fn column_x(column: usize) -> f32 {
    COMMAND_PART_X + column as f32 * COLUMN_W
}

/// Where each part of a cell starts, left to right; the last runs to the
/// cell's right edge.
pub(super) const PART_XS: [(CursorPart, f32); 2 + 2 * COLUMNS] = {
    let mut xs = [(CursorPart::Note, 0.0); 2 + 2 * COLUMNS];
    xs[1] = (CursorPart::Volume, VOLUME_PART_X);
    let mut c = 0;
    while c < COLUMNS {
        xs[2 + 2 * c] = (CursorPart::CommandType(c), column_x(c));
        xs[3 + 2 * c] = (
            CursorPart::CommandValue(c),
            column_x(c) + COMMAND_VALUE_PART_X,
        );
        c += 1;
    }
    xs
};

/// The part of `cell` at `at`: the note, the volume, then each command
/// column's type and value, side by side.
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

/// What `Ctrl+I` writes on one step ([`interpolate`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fill {
    Volume {
        at: usize,
        volume: f32,
    },
    Cmd {
        at: usize,
        column: usize,
        cmd: StepCommand,
    },
}

/// `Ctrl+I` on `part` of step `cursor`: what fills the steps between two
/// anchors, the nearest at or above the cursor and the next below it,
/// with values ramping linearly from one to the other (ADR 0023, ADR
/// 0030).
///
/// - On a command column, an anchor is a step with a command in that
///   column, and both must be of one type. The steps between have none
///   there; each that allows the type gets it, the others are skipped.
/// - On the volume part, an anchor is a note (a bare one is at 1) or a tie
///   with a step volume (ADR 0018). The bare ties between get a volume, to
///   the hundredth; rests are skipped.
///
/// `Err` is the toast when there is nothing to fill: no anchor at or above
/// the cursor or none below it, two command types, or no step between
/// that takes a value. The note part has nothing to interpolate.
pub(super) fn interpolate(
    steps: &[Step],
    cursor: usize,
    part: CursorPart,
) -> Result<Vec<Fill>, String> {
    let anchors = |value: &dyn Fn(Step) -> Option<f32>| {
        let top = (0..=cursor.min(steps.len().checked_sub(1)?))
            .rev()
            .find(|&i| value(steps[i]).is_some())?;
        let bottom = (top + 1..steps.len()).find(|&i| value(steps[i]).is_some())?;
        Some((top, bottom))
    };
    // How far step `at` is from `top` to `bottom`, 0 to 1.
    let along = |at: usize, top: usize, bottom: usize| (at - top) as f32 / (bottom - top) as f32;
    let fills = match part {
        CursorPart::Note => return Err("Ctrl+I: pick the volume or a command column".into()),
        CursorPart::Volume => {
            let Some((top, bottom)) = anchors(&|s| s.plays_volume()) else {
                return Err("Ctrl+I needs a volume at or above the cursor and one below".into());
            };
            let (from, to) = (steps[top].plays_volume(), steps[bottom].plays_volume());
            let (from, to) = (from.unwrap_or(1.0), to.unwrap_or(1.0));
            (top + 1..bottom)
                .filter(|&at| matches!(steps[at], Step::Tie { .. }))
                .map(|at| {
                    let volume = from + (to - from) * along(at, top, bottom);
                    Fill::Volume {
                        at,
                        volume: (volume * 100.0).round() / 100.0,
                    }
                })
                .collect::<Vec<_>>()
        }
        CursorPart::CommandType(column) | CursorPart::CommandValue(column) => {
            let value = |s: Step| s.cmd(column).map(|c| f32::from(c.value));
            let Some((top, bottom)) = anchors(&value) else {
                return Err(
                    "Ctrl+I needs a command at or above the cursor and one below, in this column"
                        .into(),
                );
            };
            let (from, to) = (steps[top].cmd(column), steps[bottom].cmd(column));
            let (Some(from), Some(to)) = (from, to) else {
                unreachable!("anchors hold a command");
            };
            if from.kind != to.kind {
                let (a, b) = (from.kind.info().name, to.kind.info().name);
                return Err(format!("Ctrl+I: {a} above, {b} below: it needs one type"));
            }
            let kind = from.kind;
            let (a, b) = (f32::from(from.value), f32::from(to.value));
            (top + 1..bottom)
                .filter(|&at| kind.allowed_on(steps[at].kind()))
                .map(|at| {
                    let value = (a + (b - a) * along(at, top, bottom)).round() as u8;
                    Fill::Cmd {
                        at,
                        column,
                        cmd: StepCommand { kind, value },
                    }
                })
                .collect()
        }
    };
    if fills.is_empty() {
        return Err("Ctrl+I: no step between takes a value".into());
    }
    Ok(fills)
}

/// What a grid cell shows in one command column ([`grid_command`]).
#[derive(Debug)]
pub(super) struct GridCommand {
    pub(super) kind: String,
    pub(super) value: String,
    /// The part being typed in, drawn in the accent colour.
    pub(super) typing: Option<CursorPart>,
    /// The command loses to one of its type to its right and doesn't
    /// play: drawn dimmed (ADR 0030).
    pub(super) shadowed: bool,
    /// The column holds a command.
    pub(super) holds: bool,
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
/// `typed`), then the command columns, `commands`, each as its type and
/// value.
pub(super) fn draw_step(
    d: &mut RaylibDrawHandle,
    font: &Font,
    step: Step,
    typed: Option<&str>,
    commands: &[GridCommand; COLUMNS],
    r: Rectangle,
) {
    let note_x = r.x + 8.0;
    let mid_y = r.y + r.height / 2.0;
    for (column, command) in commands.iter().enumerate() {
        let ink = |part| {
            if command.typing == Some(part) {
                theme::ACCENT
            } else if command.holds && !command.shadowed {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            }
        };
        let x = r.x + column_x(column);
        for (s, dx, part) in [
            (&command.kind, COMMAND_X, CursorPart::CommandType(column)),
            (
                &command.value,
                COMMAND_VALUE_X,
                CursorPart::CommandValue(column),
            ),
        ] {
            text(d, font, s, x + dx, r.y, ink(part));
        }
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

/// What cell `step` shows in command column `column`: the command, what's
/// typed over it on the cursor part (`typed`, the type's letters or the
/// value's hex digits, if the part is in this column), or dashes for
/// none.
pub(super) fn grid_command(
    step: Step,
    column: usize,
    typed: Option<(CursorPart, &str)>,
) -> GridCommand {
    let cmds = step.cmds();
    let mut shown = match cmds.column(column) {
        Some(cmd) => GridCommand {
            kind: cmd.kind.info().name.into(),
            value: format!("{:02X}", cmd.value),
            typing: None,
            shadowed: cmds.shadowed(column),
            holds: true,
        },
        None => GridCommand {
            kind: "---".into(),
            value: "--".into(),
            typing: None,
            shadowed: false,
            holds: false,
        },
    };
    match typed {
        Some((part @ CursorPart::CommandType(c), typed)) if c == column => {
            shown.kind = format!("{typed:_<3}");
            shown.typing = Some(part);
        }
        Some((part @ CursorPart::CommandValue(c), typed)) if c == column => {
            shown.value = format!("{typed:_<2}");
            shown.typing = Some(part);
        }
        _ => {}
    }
    shown
}

/// What cell `step` shows in each of its command columns, `typed` over
/// the cursor part's.
pub(super) fn grid_commands(
    step: Step,
    typed: Option<(CursorPart, &str)>,
) -> [GridCommand; COLUMNS] {
    std::array::from_fn(|column| grid_command(step, column, typed))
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

/// The step panel's two lines about the command in a step's column
/// `column`: the command, then its help, or that a command to its right
/// shadows it; while letters are `typed` on its type part, the types they
/// leave, then what `Enter` picks. `step` is `None` where there is no
/// step, which `missing` explains.
pub(super) fn command_lines(
    step: Option<Step>,
    column: usize,
    typed: Option<&str>,
    missing: &str,
) -> [String; 2] {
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
    let key = COLUMN_KEYS[column];
    match step.map(|s| (s.cmd(column), s.cmds().shadowed(column))) {
        None => [format!("{key} --"), missing.into()],
        Some((Some(cmd), true)) => {
            let plays = step
                .and_then(|s| s.cmds().get(cmd.kind))
                .map_or(cmd.kind, |c| c.kind);
            [
                format!("{key} {cmd}"),
                format!("doesn't play: the {} to its right does", plays.info().name),
            ]
        }
        Some((Some(cmd), false)) => [format!("{key} {cmd}"), cmd.explain()],
        Some((None, _)) => [format!("{key} --"), "type a letter, or ctrl+up/down".into()],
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
    fn a_cells_note_volume_and_commands_fit_side_by_side() {
        assert!(8.0 + text_width("C#4") <= VOLUME_PART_X);
        assert!(VOLUME_X + text_width("100") <= COMMAND_PART_X);
        assert!(COMMAND_X + text_width("ARP") <= COMMAND_VALUE_PART_X);
        assert!(COMMAND_VALUE_X + text_width("37") <= COLUMN_W);
        assert_eq!(column_x(COLUMNS), CELL_W);
    }

    #[test]
    fn every_part_has_its_place_left_to_right() {
        let parts: Vec<CursorPart> = PART_XS.iter().map(|&(p, _)| p).collect();
        assert_eq!(parts, CursorPart::ALL);
        assert!(PART_XS.windows(2).all(|w| w[0].1 < w[1].1));
        let cell = Rectangle::new(0.0, 0.0, CELL_W, 24.0);
        for part in CursorPart::ALL {
            let r = part_rect(cell, part);
            assert_eq!(part_at(cell, Vector2::new(r.x + 1.0, 1.0)), part);
        }
    }

    #[test]
    fn the_volume_column_shows_hundredths_or_dashes() {
        let tie = |volume| Step::Tie {
            cmds: crate::step_command::StepCommands::NONE,
            volume,
        };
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
    fn s_narrows_to_the_send_and_sample_commands_on_any_step() {
        use CommandType::*;
        for step in [Step::note(60, 1.0), Step::TIE, Step::REST] {
            assert_eq!(typed_types("S", step), [Sta, Sli, Srv, Sdl]);
            for (typed, picked) in [("ST", Sta), ("SL", Sli)] {
                assert_eq!(
                    type_letter(Some(&typed[..1]), step, typed.as_bytes()[1]),
                    Letter::Picked(picked)
                );
            }
            assert_eq!(typed_types("SD", step), [Sdl]);
            assert_eq!(
                type_letter(Some("S"), step, b'R'),
                Letter::Picked(CommandType::Srv)
            );
            assert_eq!(
                type_letter(Some("S"), step, b'D'),
                Letter::Picked(CommandType::Sdl)
            );
        }
    }

    #[test]
    fn the_picker_offers_every_sample_command_on_any_step() {
        use CommandType::*;
        for step in [Step::note(60, 1.0), Step::TIE, Step::REST] {
            assert_eq!(typed_types("L", step), [Lop, Len]);
            assert_eq!(typed_types("DE", step), [Del, Deg]);
            assert_eq!(typed_types("PL", step), [Ply]);
        }
    }

    #[test]
    fn a_typed_command_shows_over_the_cells_command() {
        let step = Step::note(60, 1.0)
            .with_cmd(
                1,
                Some(StepCommand {
                    kind: CommandType::Psl,
                    value: 0x2a,
                }),
            )
            .unwrap();
        let shown = grid_command(step, 1, None);
        assert_eq!((shown.kind.as_str(), shown.value.as_str()), ("PSL", "2A"));
        let shown = grid_command(step, 1, Some((CursorPart::CommandValue(1), "7")));
        assert_eq!(shown.value, "7_");
        assert_eq!(shown.typing, Some(CursorPart::CommandValue(1)));
        let other = grid_command(step, 2, Some((CursorPart::CommandValue(1), "7")));
        assert_eq!((other.value.as_str(), other.typing), ("--", None));
        let shown = grid_command(Step::REST, 0, None);
        assert_eq!((shown.kind.as_str(), shown.value.as_str()), ("---", "--"));
    }

    #[test]
    fn a_command_a_duplicate_to_its_right_shadows_is_dimmed() {
        let cmd =
            |text| Some(StepCommand::parse(text, crate::step_command::StepKind::Note).unwrap());
        let step = Step::note(60, 1.0).with_cmds(crate::step_command::StepCommands([
            cmd("TBR20"),
            cmd("ARP37"),
            cmd("TBR80"),
        ]));
        let shadowed = grid_commands(step, None).map(|c| c.shadowed);
        assert_eq!(shadowed, [true, false, false]);
        let [line, help] = command_lines(Some(step), 0, None, "");
        assert_eq!(line, "cmd TBR20");
        assert_eq!(help, "doesn't play: the TBR to its right does");
        let [line, _] = command_lines(Some(step), 2, None, "");
        assert_eq!(line, "cmd3 TBR80");
        let step = Step::note(60, 1.0).with_cmds(crate::step_command::StepCommands([
            cmd("PVB84"),
            None,
            cmd("PVX42"),
        ]));
        let [_, help] = command_lines(Some(step), 0, None, "");
        assert_eq!(help, "doesn't play: the PVX to its right does");
    }
}

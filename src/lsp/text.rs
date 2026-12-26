//! Positions in a text, which the protocol counts in lines and UTF-16
//! units, both from 0.

use gen_lsp_types::{Position, Range};

/// The byte offset of `position` in `text`. A character past the end of
/// its line is the line's end, and a line past the last one is the end of
/// the text.
pub(super) fn offset_at(text: &str, position: Position) -> usize {
    let start = match position.line {
        0 => 0,
        n => match text.match_indices('\n').nth(n as usize - 1) {
            Some((newline, _)) => newline + 1,
            None => return text.len(),
        },
    };
    let line = line_at(&text[start..]);
    let mut units = 0;
    line.char_indices()
        .find(|(_, c)| {
            let here = units;
            units += c.len_utf16() as u32;
            here >= position.character
        })
        .map_or(start + line.len(), |(i, _)| start + i)
}

/// The position of the byte `offset` of `text`.
pub(super) fn position_at(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Position {
        line: before.matches('\n').count() as u32,
        character: before[start..].encode_utf16().count() as u32,
    }
}

/// The code on `line` (from 0) of `text`: without the space around it.
pub(super) fn line_range(text: &str, line: u32) -> Range {
    let start = offset_at(text, Position { line, character: 0 });
    let code = line_at(&text[start..]);
    let start = start + (code.len() - code.trim_start().len());
    let code = code.trim();
    Range {
        start: position_at(text, start),
        end: position_at(text, start + code.len()),
    }
}

/// The first line of `text`, without its end.
fn line_at(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[test]
    fn positions_count_utf16_units() {
        // `é` is 2 bytes and 1 unit, the cat 4 bytes and 2 units.
        let text = "one\né🐱x\r\nlast";
        for (position, offset) in [
            (at(0, 0), 0),
            (at(0, 3), 3),
            (at(1, 0), 4),
            (at(1, 1), 6),
            (at(1, 3), 10),
            (at(1, 4), 11),
            (at(2, 4), 17),
        ] {
            assert_eq!(offset_at(text, position), offset, "{position:?}");
            assert_eq!(position_at(text, offset), position, "{offset}");
        }
    }

    #[test]
    fn a_position_past_the_end_is_the_end() {
        assert_eq!(offset_at("ab\ncd", at(0, 9)), 2);
        assert_eq!(offset_at("ab\ncd", at(7, 0)), 5);
        assert_eq!(offset_at("", at(3, 3)), 0);
    }

    #[test]
    fn a_lines_range_leaves_the_space_around_it_out() {
        let range = |a, b| Range { start: a, end: b };
        let text = "x\n\t é = 1  \r\n\n";
        assert_eq!(line_range(text, 1), range(at(1, 2), at(1, 7)));
        assert_eq!(line_range(text, 2), range(at(2, 0), at(2, 0)));
        assert_eq!(line_range("", 0), range(at(0, 0), at(0, 0)));
    }
}

//! Lua text split into tokens, so that a string or a comment is never
//! taken for code. It reads text that is still being typed, so it accepts
//! any: a string that isn't closed ends with its line, a comment or long
//! string that isn't ends with the text.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A name or a keyword.
    Name,
    Number,
    /// An operator or a bracket: `..` and `==` are one symbol each.
    Symbol,
    String {
        closed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub kind: Kind,
    /// Its bytes in the text. A string's are its contents, without the
    /// quotes.
    pub range: Range<usize>,
}

/// The symbols of more than one character, longest first.
const LONG_SYMBOLS: [&str; 10] = ["...", "..", "::", "==", "~=", "<=", ">=", "//", "<<", ">>"];

/// The tokens of `text`, without its comments and space.
pub(super) fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = vec![];
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if text[at..].starts_with("--") {
            at = match long_bracket(text, at + 2) {
                Some(long) => long.end,
                None => end_of_run(bytes, at, |b| b != b'\n'),
            };
            continue;
        }
        let (kind, range, end) = if let Some(long) = long_bracket(text, at) {
            let closed = long.closed;
            (Kind::String { closed }, long.contents, long.end)
        } else if byte == b'"' || byte == b'\'' {
            let (contents, closed) = short_string(bytes, at);
            let end = contents.end + usize::from(closed);
            (Kind::String { closed }, contents, end)
        } else if is_name(byte) && !byte.is_ascii_digit() {
            let end = end_of_run(bytes, at, is_name);
            (Kind::Name, at..end, end)
        } else if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
        {
            let end = end_of_run(bytes, at, |b| is_name(b) || b == b'.');
            (Kind::Number, at..end, end)
        } else {
            let long = LONG_SYMBOLS.iter().find(|s| text[at..].starts_with(**s));
            let end = at + long.map_or(1, |s| s.len());
            (Kind::Symbol, at..end, end)
        };
        tokens.push(Token { kind, range });
        at = end;
    }
    tokens
}

/// Any byte outside ASCII counts, as in LuaJIT, so that a token never ends
/// inside a character.
fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

fn end_of_run(bytes: &[u8], from: usize, part_of_it: impl Fn(u8) -> bool) -> usize {
    bytes[from..]
        .iter()
        .position(|&b| !part_of_it(b))
        .map_or(bytes.len(), |length| from + length)
}

/// The contents of the quoted string that opens at `open`, and whether it
/// is closed.
fn short_string(bytes: &[u8], open: usize) -> (Range<usize>, bool) {
    let start = open + 1;
    let mut at = start;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' if bytes.get(at + 1) == Some(&b'z') => {
                at = end_of_run(bytes, at + 2, |b| b.is_ascii_whitespace());
            }
            // The next one is part of the string whatever it is, a line's
            // end (which Windows writes in two) included.
            b'\\' if bytes[at + 1..].starts_with(b"\r\n") => at += 3,
            b'\\' => at += 2,
            b'\n' | b'\r' => return (start..at, false),
            _ if byte == bytes[open] => return (start..at, true),
            _ => at += 1,
        }
    }
    (start..bytes.len(), false)
}

struct Long {
    contents: Range<usize>,
    end: usize,
    closed: bool,
}

/// The `[[...]]` or `[=[...]=]` that opens at `open`, if one does.
fn long_bracket(text: &str, open: usize) -> Option<Long> {
    let inside = text[open..].strip_prefix('[')?;
    let level = inside.len() - inside.trim_start_matches('=').len();
    inside[level..].strip_prefix('[')?;
    let start = open + level + 2;
    let close = format!("]{}]", "=".repeat(level));
    let found = text[start..].find(&close);
    let contents = start..found.map_or(text.len(), |length| start + length);
    Some(Long {
        end: contents.end + found.map_or(0, |_| close.len()),
        contents,
        closed: found.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSED: Kind = Kind::String { closed: true };
    const OPEN: Kind = Kind::String { closed: false };

    fn read(text: &str) -> Vec<(Kind, &str)> {
        tokens(text)
            .into_iter()
            .map(|t| (t.kind, &text[t.range]))
            .collect()
    }

    fn texts(text: &str) -> Vec<&str> {
        read(text).into_iter().map(|(_, text)| text).collect()
    }

    #[test]
    fn code_is_split_into_names_numbers_and_symbols() {
        assert_eq!(
            read("cls(gfx.COLOR_RED, 0x1F)"),
            [
                (Kind::Name, "cls"),
                (Kind::Symbol, "("),
                (Kind::Name, "gfx"),
                (Kind::Symbol, "."),
                (Kind::Name, "COLOR_RED"),
                (Kind::Symbol, ","),
                (Kind::Number, "0x1F"),
                (Kind::Symbol, ")"),
            ]
        );
        assert_eq!(
            texts("a..b.c == .5"),
            ["a", "..", "b", ".", "c", "==", ".5"]
        );
        assert_eq!(texts("é = '猫' §"), ["é", "=", "猫", "§"]);
    }

    #[test]
    fn comments_are_left_out() {
        assert_eq!(texts("a -- b 'c\nd"), ["a", "d"]);
        assert_eq!(texts("a --[[ b\n c ]] d"), ["a", "d"]);
        assert_eq!(texts("a --[==[ ]] ]=] ]==] d"), ["a", "d"]);
        assert_eq!(texts("a --[=b\nc"), ["a", "c"]);
        assert_eq!(texts("a --[[ b\nc"), ["a"]);
    }

    #[test]
    fn a_string_is_its_contents() {
        assert_eq!(read(r#""a -- b""#), [(CLOSED, "a -- b")]);
        assert_eq!(read(r#"'a "b" \' c'"#), [(CLOSED, r#"a "b" \' c"#)]);
        assert_eq!(read(r#""\\""#), [(CLOSED, r"\\")]);
        assert_eq!(read(r#""""#), [(CLOSED, "")]);
        assert_eq!(read("[[a\n'b]]"), [(CLOSED, "a\n'b")]);
        assert_eq!(read("[=[a]]b]=]"), [(CLOSED, "a]]b")]);
        assert_eq!(texts("t[1]"), ["t", "[", "1", "]"]);
    }

    #[test]
    fn an_escaped_line_end_keeps_the_string_going() {
        for text in ["'a\\\nb' c", "'a\\\r\nb' c", "'a\\z \n\n b' c"] {
            assert_eq!(read(text)[1], (Kind::Name, "c"), "{text:?}");
        }
    }

    #[test]
    fn a_string_that_isnt_closed_ends_with_its_line() {
        assert_eq!(read("'a b\nc"), [(OPEN, "a b"), (Kind::Name, "c")]);
        assert_eq!(read("'a\r\nc"), [(OPEN, "a"), (Kind::Name, "c")]);
        assert_eq!(read("'a"), [(OPEN, "a")]);
        assert_eq!(read("'"), [(OPEN, "")]);
        assert_eq!(read("'a\\"), [(OPEN, "a\\")]);
        assert_eq!(read("[[a\nb"), [(OPEN, "a\nb")]);
    }
}

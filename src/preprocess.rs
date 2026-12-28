//! Chunk preparation: every Lua file a game loads (main script,
//! `require`d modules, the export-time config VM, the dev compile check)
//! passes through [`preprocess`] before `lua.load()`, on every Lua VM.
//! It first strips a leading UTF-8 BOM and a `#` first line, which
//! `luaL_loadfile` and LuaJIT skip but loading a buffer does not. For a
//! `luajit` game it then runs the **dialect check** (see
//! [`check_dialect`]), and finally it rewrites compound-assignment
//! operators.
//!
//! Stock Lua has no `+=`/`-=`/etc.; we rewrite them to plain
//! `LHS = LHS op (RHS)`.
//!
//! The rewrite is intentionally line-anchored, matching PICO-8's
//! preprocessor: a line whose body parses as `<indent> LHS op= RHS
//! [trailing comment]` becomes `<indent> LHS = LHS op (RHS) [trailing
//! comment]`. Any other shape (compound op inside `if cond then ... end`,
//! inside a `for` body, on the RHS of another expression, etc.) is left
//! alone, and the user keeps writing stock Lua.
//!
//! Long strings (`[[ ... ]]`, `[==[ ... ]==]`) and block comments
//! (`--[[ ... ]]`, `--[==[ ... ]==]`) can span lines, so a per-line
//! lexer state machine tracks "are we currently inside one of those?"
//! and refuses to rewrite anything until we're back in code mode.
//!
//! Known limitation: the LHS is duplicated verbatim, same as PICO-8 —
//! `t[f()] += 1` evaluates `f()` twice. Documented; if anyone hits it
//! they can rewrite the line by hand.

use std::ops::ControlFlow;

use crate::lua_vm::LuaVm;

/// Operators we rewrite. The text is matched as-is at the source level
/// once the LHS has been consumed and trailing whitespace skipped.
const COMPOUND_OPS: &[(&str, &str)] = &[
    ("+=", "+"),
    ("-=", "-"),
    ("*=", "*"),
    ("/=", "/"),
    ("%=", "%"),
];

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum LexState {
    Code,
    /// Inside a `--[==[ ... ]==]` block comment with `level` `=` signs.
    BlockComment(usize),
    /// Inside a `[==[ ... ]==]` long-string literal with `level` `=` signs.
    LongString(usize),
}

/// Syntax LuaJIT accepts but Lua 5.5 can't parse, found by the
/// **dialect check** in a `luajit` game. `line` is 1-based and counts
/// lines of the file as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for DialectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// Prepares a Lua file for loading by a game on Lua VM `vm`: strips a
/// BOM and a `#` first line, runs the dialect check for a `luajit` game
/// (an error names the line), then rewrites compound-assignment lines.
/// Bytes that aren't valid UTF-8 skip the rewrite so the Lua parser
/// produces the real error rather than us masking it.
pub fn preprocess(src: &[u8], vm: LuaVm) -> Result<Vec<u8>, DialectError> {
    let src = strip_file_prefix(src);
    if vm == LuaVm::Luajit {
        check_dialect(src)?;
    }
    Ok(rewrite_compound_ops(src))
}

/// The **dialect check**: a lexical pass that finds what LuaJIT reads
/// but Lua 5.5 can't parse, so a `luajit` game stays portable to the
/// platforms that run it on `lua55`. It flags `LL`/`ULL`/`i` number
/// suffixes, `0b` binary literals, and non-ASCII bytes outside strings
/// and comments (LuaJIT reads them as identifier characters). It also
/// flags what Lua 5.5 reads but LuaJIT can't (`//`, the bitwise
/// operators, `<const>`/`<close>`): on a platform that runs the game on
/// `lua55` those would pass dev and export, then break on LuaJIT.
/// Strings, long strings and comments are skipped. Anything malformed on both
/// VMs is left for the Lua parser to report; this is not a parser, and
/// the export gate covers what it can't see.
fn check_dialect(s: &[u8]) -> Result<(), DialectError> {
    let found = scan_code(s, |token, line| {
        let message = match token {
            Token::Number(text) => {
                let text = String::from_utf8_lossy(text);
                luajit_only_number(&text)
                    .map(|what| format!("{what} '{text}' is LuaJIT-only; Lua 5.5 can't read it"))
            }
            Token::Other(rest) if rest[0] >= 0x80 => Some(
                "non-ASCII character outside a string or comment is LuaJIT-only; \
                 Lua 5.5 identifiers are ASCII"
                    .to_string(),
            ),
            Token::Other(rest) => lua55_only_syntax(rest)
                .map(|what| format!("{what} is Lua 5.5-only; LuaJIT can't read it")),
            Token::Name(_) | Token::ShortString(_) => None,
        };
        match message {
            Some(message) => ControlFlow::Break(DialectError { line, message }),
            None => ControlFlow::Continue(()),
        }
    });
    found.map_or(Ok(()), Err)
}

/// Whether Lua file `src` names `name` in code: as a name (`t.name`,
/// `{ name = 1 }`), or as a short string that is exactly `name`
/// (`t["name"]`). Comments, long strings and longer strings don't count.
pub fn names_in_code(src: &[u8], name: &str) -> bool {
    let name = name.as_bytes();
    scan_code(strip_file_prefix(src), |token, _| match token {
        Token::Name(t) | Token::ShortString(t) if t == name => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    })
    .is_some()
}

/// The lines (from 1) of Lua file `src` that use the global table
/// `namespace` in code, as `namespace.<name>`: not a field of the same
/// name (`t.namespace.x`, `t:namespace`). Comments and strings, long ones
/// included, don't count.
#[cfg(desktop)]
pub fn namespace_lines(src: &[u8], namespace: &str) -> Vec<usize> {
    let s = strip_file_prefix(src);
    let mut lines: Vec<usize> = Vec::new();
    scan_code(s, |token, line| {
        if let Token::Name(name) = token
            && name == namespace.as_bytes()
            && lines.last() != Some(&line)
        {
            // A name token is a slice of `s`: where it sits there.
            let at = name.as_ptr() as usize - s.as_ptr() as usize;
            let after = &s[at + name.len()..];
            let a_field = match at.checked_sub(1).map(|i| s[i]) {
                Some(b':') => true,
                // `..namespace.x` concatenates it; `t.namespace` is a field.
                Some(b'.') => at < 2 || s[at - 2] != b'.',
                _ => false,
            };
            if !a_field
                && after.first() == Some(&b'.')
                && after.get(1).is_some_and(|&c| is_ident_start(c))
            {
                lines.push(line);
            }
        }
        ControlFlow::<()>::Continue(())
    });
    lines
}

/// What a [`CodeToken`] is.
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeTokenKind {
    Name,
    Number,
    /// A quoted string; its span holds the quotes.
    String,
    /// Any other byte of code: an operator or a bracket. Whitespace and
    /// runs of `.` are not tokens.
    Punct,
}

/// A piece of Lua code, as a byte span of the file and the line (from 1)
/// it starts on.
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeToken {
    pub kind: CodeTokenKind,
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

/// Every piece of code in Lua file `src`, in order: comments and long
/// strings are skipped, as [`namespace_lines`] skips them. Spans index
/// `src` as given (a BOM or `#` first line included).
#[cfg(desktop)]
pub fn code_tokens(src: &[u8]) -> Vec<CodeToken> {
    let s = strip_file_prefix(src);
    let base = src.len() - s.len();
    let at = |piece: &[u8]| base + (piece.as_ptr() as usize - s.as_ptr() as usize);
    let mut out = Vec::new();
    scan_code(s, |token, line| {
        let (kind, start, end) = match token {
            Token::Name(t) => (CodeTokenKind::Name, at(t), at(t) + t.len()),
            Token::Number(t) => (CodeTokenKind::Number, at(t), at(t) + t.len()),
            Token::ShortString(t) => {
                let open = at(t) - 1;
                let after = at(t) + t.len();
                let closed = src.get(after) == Some(&src[open]);
                (CodeTokenKind::String, open, after + usize::from(closed))
            }
            Token::Other(rest) if rest[0].is_ascii_whitespace() => {
                return ControlFlow::Continue(());
            }
            Token::Other(rest) => (CodeTokenKind::Punct, at(rest), at(rest) + 1),
        };
        out.push(CodeToken {
            kind,
            start,
            end,
            line,
        });
        ControlFlow::<()>::Continue(())
    });
    out
}

/// Whether the name `token` of Lua file `src` is a field or a method
/// (`t.name`, `t:name`), spaces around the `.` or `:` or not, rather than a
/// variable.
#[cfg(desktop)]
pub fn is_field_name(src: &[u8], token: &CodeToken) -> bool {
    match src[..token.start].trim_ascii_end() {
        [.., b':', b':'] | [.., b'.', b'.'] => false,
        [.., b':' | b'.'] => true,
        _ => false,
    }
}

/// A piece of Lua code found by [`scan_code`].
enum Token<'a> {
    Name(&'a [u8]),
    Number(&'a [u8]),
    /// A quoted string's contents, escapes as written.
    ShortString(&'a [u8]),
    /// Any other byte that starts code (an operator, a bracket, a stray
    /// byte), with the rest of the input after it. Runs of `.` are not
    /// reported.
    Other(&'a [u8]),
}

/// A lexical pass over Lua file `s` that skips comments and long
/// strings and hands every other [`Token`], with its 1-based line, to
/// `visit` until it breaks. Not a parser: malformed code is lexed as
/// best it can be, for the Lua parser to report.
fn scan_code<B>(s: &[u8], mut visit: impl FnMut(Token<'_>, usize) -> ControlFlow<B>) -> Option<B> {
    let mut line = 1;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let start = i;
        let token = if c == b'\n' || c == b'\r' {
            i = skip_newline(s, i);
            line += 1;
            None
        } else if c == b'-' && s.get(i + 1) == Some(&b'-') {
            if let Some(level) = long_bracket_level(&s[i + 2..]) {
                i = skip_long_bracket(s, i + 2 + level + 2, level, &mut line);
            } else {
                while i < s.len() && s[i] != b'\n' && s[i] != b'\r' {
                    i += 1;
                }
            }
            None
        } else if let Some(level) = long_bracket_level(&s[i..]) {
            i = skip_long_bracket(s, i + level + 2, level, &mut line);
            None
        } else if c == b'"' || c == b'\'' {
            let string_line = line;
            i = skip_short_string(s, i, &mut line);
            let closed = i > start + 1 && s[i - 1] == c;
            let end = if closed { i - 1 } else { i };
            // A string's line is where it opens.
            match visit(Token::ShortString(&s[start + 1..end]), string_line) {
                ControlFlow::Break(b) => return Some(b),
                ControlFlow::Continue(()) => None,
            }
        } else if is_ident_start(c) {
            while i < s.len() && is_ident_cont(s[i]) {
                i += 1;
            }
            Some(Token::Name(&s[start..i]))
        } else if c.is_ascii_digit() || (c == b'.' && s.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i = scan_number(s, i);
            Some(Token::Number(&s[start..i]))
        } else if c == b'.' {
            // `..` and `...` must not start a number on the next `.`.
            while i < s.len() && s[i] == b'.' {
                i += 1;
            }
            None
        } else {
            i += 1;
            Some(Token::Other(&s[start..]))
        };
        if let Some(token) = token
            && let ControlFlow::Break(b) = visit(token, line)
        {
            return Some(b);
        }
    }
    None
}

/// What makes code starting at `s[0]` Lua-5.5-only, if anything: the
/// `//` floor division, the bitwise operators `& | ~ << >>` (`~` other
/// than in `~=`), or a `<const>` / `<close>` variable attribute. Each
/// message names a replacement both VMs read.
fn lua55_only_syntax(s: &[u8]) -> Option<String> {
    let op = |text: &str, instead: &str| Some(format!("operator '{text}' (use {instead})"));
    match (s[0], s.get(1)) {
        (b'/', Some(b'/')) => op("//", "math.floor(a / b)"),
        (b'&', _) => op("&", "bit.band"),
        (b'|', _) => op("|", "bit.bor"),
        (b'~', next) if next != Some(&b'=') => op("~", "bit.bxor or bit.bnot"),
        (b'<', Some(b'<')) => op("<<", "bit.lshift"),
        (b'>', Some(b'>')) => op(">>", "bit.rshift"),
        (b'<', _) => variable_attribute(&s[1..])
            .map(|name| format!("variable attribute '<{name}>' (drop it)")),
        _ => None,
    }
}

/// The attribute name if `s` (just after a `<`) reads `const>` or
/// `close>`, with optional spaces around the name.
fn variable_attribute(s: &[u8]) -> Option<&'static str> {
    let s = s.trim_ascii_start();
    let name = ["const", "close"]
        .into_iter()
        .find(|n| s.starts_with(n.as_bytes()))?;
    let rest = &s[name.len()..];
    let ident_ends = rest.first().is_none_or(|&b| !is_ident_cont(b));
    (ident_ends && rest.trim_ascii_start().first() == Some(&b'>')).then_some(name)
}

/// Index just past the line break at `i`: `\r\n` and `\n\r` count as
/// one, as in Lua's lexer.
fn skip_newline(s: &[u8], i: usize) -> usize {
    match (s[i], s.get(i + 1)) {
        (b'\r', Some(b'\n')) | (b'\n', Some(b'\r')) => i + 2,
        _ => i + 1,
    }
}

/// From inside a long bracket of `level`, returns the index just past
/// its `]==]` close (or the end of input), counting lines.
fn skip_long_bracket(s: &[u8], mut i: usize, level: usize, line: &mut usize) -> usize {
    while i < s.len() {
        match s[i] {
            b'\n' | b'\r' => {
                i = skip_newline(s, i);
                *line += 1;
            }
            b']' => {
                let eqs = s[i + 1..].iter().take_while(|&&b| b == b'=').count();
                if eqs == level && s.get(i + 1 + eqs) == Some(&b']') {
                    return i + eqs + 2;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    i
}

/// From the opening quote at `i`, returns the index just past the
/// closing one. An escaped line break (`\` + newline, or inside `\z`)
/// counts a line; an unescaped one ends the (malformed) string there.
fn skip_short_string(s: &[u8], mut i: usize, line: &mut usize) -> usize {
    let quote = s[i];
    i += 1;
    while i < s.len() {
        match s[i] {
            c if c == quote => return i + 1,
            b'\n' | b'\r' => return i,
            b'\\' if i + 1 < s.len() => {
                if matches!(s[i + 1], b'\n' | b'\r') {
                    i = skip_newline(s, i + 1);
                    *line += 1;
                } else if s[i + 1] == b'z' {
                    i += 2;
                    while i < s.len() && s[i].is_ascii_whitespace() {
                        if matches!(s[i], b'\n' | b'\r') {
                            i = skip_newline(s, i);
                            *line += 1;
                        } else {
                            i += 1;
                        }
                    }
                } else {
                    i += 2;
                }
            }
            _ => i += 1,
        }
    }
    i
}

/// Index just past a numeral starting at `i`, read the way LuaJIT reads
/// one: identifier characters and `.`, plus a sign right after an
/// exponent letter.
fn scan_number(s: &[u8], mut i: usize) -> usize {
    let start = i;
    while i < s.len() {
        let c = s[i];
        let sign_after_exp =
            i > start && matches!(c, b'+' | b'-') && matches!(s[i - 1], b'e' | b'E' | b'p' | b'P');
        if c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || sign_after_exp {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// What makes numeral `text` LuaJIT-only, if anything: a `0b` prefix, or
/// an `LL`/`ULL`/`i` suffix on a numeral Lua 5.5 reads. Numerals neither
/// VM reads return `None`, for the parser to report.
fn luajit_only_number(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("0b") {
        return Some("binary literal");
    }
    let base = ["ull", "ll", "i"]
        .iter()
        .find_map(|suffix| lower.strip_suffix(suffix))?;
    is_lua55_numeral(base).then_some("number suffix in")
}

/// Whether Lua 5.5 reads lowercase `s` as a numeral: decimal
/// `d[.d][e[±]d]` or hex `0x h[.h][p[±]d]`, with at least one mantissa
/// digit.
fn is_lua55_numeral(s: &str) -> bool {
    let (is_digit, exp, body): (fn(&u8) -> bool, u8, &str) = match s.strip_prefix("0x") {
        Some(rest) => (u8::is_ascii_hexdigit, b'p', rest),
        None => (u8::is_ascii_digit, b'e', s),
    };
    let b = body.as_bytes();
    let (mantissa, exponent) = match b.iter().position(|&c| c == exp) {
        Some(p) => (&b[..p], Some(&b[p + 1..])),
        None => (b, None),
    };
    let (int, frac) = match mantissa.iter().position(|&c| c == b'.') {
        Some(p) => (&mantissa[..p], &mantissa[p + 1..]),
        None => (mantissa, &[][..]),
    };
    let mantissa_ok = (!int.is_empty() || !frac.is_empty())
        && int.iter().all(is_digit)
        && frac.iter().all(is_digit);
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e
            .strip_prefix(b"+")
            .or_else(|| e.strip_prefix(b"-"))
            .unwrap_or(e);
        !e.is_empty() && e.iter().all(u8::is_ascii_digit)
    });
    mantissa_ok && exponent_ok
}

/// Rewrites compound-assignment lines (see the module docs).
fn rewrite_compound_ops(src: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(src) else {
        return src.to_vec();
    };
    let mut out = String::with_capacity(text.len() + 32);
    let mut state = LexState::Code;
    for raw_line in text.split_inclusive('\n') {
        let (body, nl) = split_trailing_newline(raw_line);
        let rewritten = if state == LexState::Code {
            try_rewrite_compound_line(body)
        } else {
            None
        };
        match rewritten {
            Some(s) => out.push_str(&s),
            None => out.push_str(body),
        }
        out.push_str(nl);
        state = advance_lex_state(state, body);
    }
    out.into_bytes()
}

/// Strips what `luaL_loadfile` skips but loading a buffer does not: a
/// leading UTF-8 BOM, then a first line starting with `#` (e.g. `#!`).
/// LuaJIT's loader skips both too, so this keeps every Lua VM (and the
/// web build) reading the same files. The `#` line's terminator stays,
/// so line numbers in errors still match the file.
fn strip_file_prefix(src: &[u8]) -> &[u8] {
    let src = src.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(src);
    if src.first() != Some(&b'#') {
        return src;
    }
    let line_end = src
        .iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .unwrap_or(src.len());
    &src[line_end..]
}

fn split_trailing_newline(line: &str) -> (&str, &str) {
    if let Some(stripped) = line.strip_suffix("\r\n") {
        (stripped, &line[stripped.len()..])
    } else if let Some(stripped) = line.strip_suffix('\n') {
        (stripped, &line[stripped.len()..])
    } else {
        (line, "")
    }
}

/// Attempts to rewrite a single line that is *entirely* in code mode at
/// its start. Returns Some(new_line_body) on a successful match, None
/// otherwise (in which case the caller emits the line unchanged).
///
/// The match shape is:
///
/// ```text
/// <indent> <LHS> <ws>* <op>= <ws>* <rhs> [trailing_short_comment]?
/// ```
///
/// where LHS is `name (.name | [bracket_balanced])*` and `rhs` is the
/// remainder of the line up to a trailing `--` short comment (or end).
/// Long-string starts (`[[`, `[=[`, ...) and block-comment starts
/// (`--[[`) inside the rhs disqualify the rewrite, since splicing them
/// inside the generated parens would change their parse.
fn try_rewrite_compound_line(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let indent_end = bytes.iter().position(|c| !is_horiz_ws(*c))?;
    let lhs_end = scan_lhs(bytes, indent_end)?;
    let mut i = lhs_end;
    while i < bytes.len() && is_horiz_ws(bytes[i]) {
        i += 1;
    }
    let (op_text, plain_op) = match_compound_op(&bytes[i..])?;
    let after_op = i + op_text.len();
    let mut j = after_op;
    while j < bytes.len() && is_horiz_ws(bytes[j]) {
        j += 1;
    }
    let rhs_start = j;

    // Find where the RHS ends: at a trailing short comment (`--` not
    // followed by `[[` / `[=[`...) or end of line. Inside the RHS we
    // can't accept a long-string or block-comment start, since those
    // could change parse when we wrap the rhs in parens.
    let (rhs_end, trailing) = locate_rhs_end(bytes, rhs_start)?;

    let indent = &line[..indent_end];
    let lhs = &line[indent_end..lhs_end];
    let rhs = line[rhs_start..rhs_end].trim_end_matches(is_horiz_ws_char);
    if rhs.is_empty() {
        return None;
    }

    let mut out = String::with_capacity(line.len() + lhs.len() + 8);
    out.push_str(indent);
    out.push_str(lhs);
    out.push_str(" = ");
    out.push_str(lhs);
    out.push(' ');
    out.push_str(plain_op);
    out.push_str(" (");
    out.push_str(rhs);
    out.push(')');
    out.push_str(trailing);
    Some(out)
}

/// Walks an LHS starting at `start`, returning the byte index just past
/// it, or None if the bytes there don't form a valid simple lvalue
/// (`name`, `name.name`, `name[expr]`, `name.foo[bar].baz`, etc.).
///
/// Function-call segments like `f()` and method calls like `t:m()`
/// aren't allowed — neither is a valid assignment target by itself, and
/// admitting them just adds parse complexity without buying real cases.
fn scan_lhs(s: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if i >= s.len() || !is_ident_start(s[i]) {
        return None;
    }
    i += 1;
    while i < s.len() && is_ident_cont(s[i]) {
        i += 1;
    }
    loop {
        if i + 1 < s.len() && s[i] == b'.' && s[i + 1] != b'.' {
            // .name segment. The `s[i + 1] != b'.'` guard prevents
            // chewing into a `..` concat operator that happens to follow
            // an identifier (e.g. `s = a..b`).
            i += 1;
            if i >= s.len() || !is_ident_start(s[i]) {
                return None;
            }
            i += 1;
            while i < s.len() && is_ident_cont(s[i]) {
                i += 1;
            }
        } else if i < s.len() && s[i] == b'[' {
            // Bracket-balanced segment. Strings inside aren't tokenized
            // (a `]` inside a `"..."` would confuse us); typical game
            // code uses numeric or identifier indexes, which are safe.
            let mut depth: i32 = 1;
            i += 1;
            while i < s.len() && depth > 0 {
                match s[i] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            if depth != 0 {
                return None;
            }
        } else {
            break;
        }
    }
    Some(i)
}

/// At byte position 0 of `s`, returns `(matched_text, plain_op)` if one
/// of the compound operators starts there. `plain_op` is what we splice
/// into the rewritten line (e.g. `+=` → `+`).
fn match_compound_op(s: &[u8]) -> Option<(&'static str, &'static str)> {
    for (text, plain) in COMPOUND_OPS {
        if s.starts_with(text.as_bytes()) {
            return Some((text, plain));
        }
    }
    None
}

/// Walks the line from `start` and returns `(rhs_end, trailing)` where
/// `trailing` is a trailing short-comment (`-- ...`) we need to preserve
/// outside the parentheses. Returns None when the RHS contains a long-
/// string opener (`[[`, `[=[`, ...) or a block-comment opener
/// (`--[[`, `--[=[`, ...) — splicing those inside parens could change
/// the program's parse.
fn locate_rhs_end(s: &[u8], start: usize) -> Option<(usize, &str)> {
    let mut i = start;
    let mut in_short_string: Option<u8> = None;
    while i < s.len() {
        let c = s[i];
        if let Some(q) = in_short_string {
            if c == b'\\' && i + 1 < s.len() {
                i += 2;
                continue;
            }
            if c == q {
                in_short_string = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            in_short_string = Some(c);
            i += 1;
            continue;
        }
        if c == b'[' && long_bracket_level(&s[i..]).is_some() {
            // `[[`, `[=[`, ...: starts a long string. Refuse to rewrite.
            return None;
        }
        if c == b'-' && i + 1 < s.len() && s[i + 1] == b'-' {
            // Comment. If it's `--[[` or `--[==[`, it's a block comment;
            // refuse. Otherwise it's a short comment running to EOL.
            if i + 2 < s.len() && s[i + 2] == b'[' && long_bracket_level(&s[i + 2..]).is_some() {
                return None;
            }
            // Trailing short comment kept outside the parentheses so it
            // doesn't end up inside the generated `(...)`.
            let comment_start = trim_horiz_ws_left(s, i, start);
            let comment = std::str::from_utf8(&s[comment_start..]).ok()?;
            return Some((comment_start, comment));
        }
        i += 1;
    }
    if in_short_string.is_some() {
        // Unterminated string literal — let the Lua parser report it.
        return None;
    }
    Some((s.len(), ""))
}

/// Walks back from `from` skipping trailing horizontal whitespace, but
/// never past `floor`. Used when peeling a trailing `-- ...` comment off
/// the rhs so we don't carry the indentation between rhs and `--` into
/// the generated parentheses.
fn trim_horiz_ws_left(s: &[u8], from: usize, floor: usize) -> usize {
    let mut k = from;
    while k > floor && is_horiz_ws(s[k - 1]) {
        k -= 1;
    }
    k
}

/// If `s` starts with a long-bracket opener (`[`, `[=`, `[==`, ..., `[`),
/// returns Some(level) where level is the number of `=` signs. Otherwise
/// None. Used both for long-string detection and for `--[[` block
/// comments.
fn long_bracket_level(s: &[u8]) -> Option<usize> {
    if s.is_empty() || s[0] != b'[' {
        return None;
    }
    let mut k = 1;
    while k < s.len() && s[k] == b'=' {
        k += 1;
    }
    if k < s.len() && s[k] == b'[' {
        Some(k - 1)
    } else {
        None
    }
}

/// Single-line lex pass to update the across-line state. Walks through
/// short strings and short comments (which always end on the same line),
/// and tracks entry/exit of long strings and block comments.
fn advance_lex_state(start: LexState, line: &str) -> LexState {
    let s = line.as_bytes();
    let mut state = start;
    let mut i = 0;
    while i < s.len() {
        match state {
            LexState::Code => {
                let c = s[i];
                if c == b'-' && i + 1 < s.len() && s[i + 1] == b'-' {
                    // Comment of some kind.
                    if let Some(level) = long_bracket_level(&s[i + 2..]) {
                        state = LexState::BlockComment(level);
                        i += 2 + level + 2;
                        continue;
                    }
                    // Short comment: rest of line is comment, but state
                    // stays Code for the next line.
                    return LexState::Code;
                }
                if c == b'"' || c == b'\'' {
                    // Short string. Skip past matching quote on this line.
                    let q = c;
                    i += 1;
                    while i < s.len() && s[i] != q {
                        if s[i] == b'\\' && i + 1 < s.len() {
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                    if i < s.len() {
                        i += 1;
                    }
                    continue;
                }
                if c == b'['
                    && let Some(level) = long_bracket_level(&s[i..])
                {
                    state = LexState::LongString(level);
                    i += level + 2;
                    continue;
                }
                i += 1;
            }
            LexState::BlockComment(level) | LexState::LongString(level) => {
                if s[i] == b']' {
                    let mut k = i + 1;
                    let mut count = 0;
                    while k < s.len() && s[k] == b'=' {
                        count += 1;
                        k += 1;
                    }
                    if count == level && k < s.len() && s[k] == b']' {
                        state = LexState::Code;
                        i = k + 1;
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    state
}

#[inline]
fn is_horiz_ws(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
#[inline]
fn is_horiz_ws_char(c: char) -> bool {
    c == ' ' || c == '\t'
}
#[inline]
fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}
#[inline]
fn is_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pp(src: &str) -> String {
        String::from_utf8(preprocess(src.as_bytes(), LuaVm::Lua55).unwrap()).unwrap()
    }

    /// The dialect error a `luajit` game gets for `src`.
    fn jit_err(src: &str) -> DialectError {
        match preprocess(src.as_bytes(), LuaVm::Luajit) {
            Ok(out) => panic!("{src:?} passed: {:?}", String::from_utf8_lossy(&out)),
            Err(e) => e,
        }
    }

    fn jit_ok(src: &str) {
        if let Err(e) = preprocess(src.as_bytes(), LuaVm::Luajit) {
            panic!("{src:?} was flagged: {e}");
        }
    }

    #[test]
    fn reports_each_luajit_only_number_on_its_line() {
        for (src, line, needle) in [
            ("x = 1LL\n", 1, "1LL"),
            ("x = 1\ny = 2ULL\n", 2, "2ULL"),
            ("x = 1\n\ny = 0xffull\n", 3, "0xffull"),
            ("x = 1\r\ny = 3i\n", 2, "3i"),
            ("x = 1\ny = 1.5e3I\n", 2, "1.5e3I"),
            ("a = {\n 1,\n 0b1010,\n}\n", 3, "0b1010"),
            ("x = 0B11\n", 1, "0B11"),
        ] {
            let e = jit_err(src);
            assert_eq!(e.line, line, "{src:?}: {e}");
            assert!(e.message.contains(needle), "{src:?}: {e}");
        }
    }

    #[test]
    fn reports_each_lua55_only_operator_on_its_line() {
        for (src, line, needle) in [
            ("x = 7 // 2\n", 1, "'//'"),
            ("x = 1\ny = a & b\n", 2, "'&'"),
            ("x = a | b\n", 1, "'|'"),
            ("x = 1\n\nx = a ~ b\n", 3, "'~'"),
            ("x = ~a\n", 1, "'~'"),
            ("x = 1 << 4\n", 1, "'<<'"),
            ("x = 1\r\ny = 256 >> 4\n", 2, "'>>'"),
            ("x = 1\nx //= 2\n", 2, "'//'"),
            ("local N <const> = 4\n", 1, "'<const>'"),
            ("local f < close > = io.open(p)\n", 1, "'<close>'"),
        ] {
            let e = jit_err(src);
            assert_eq!(e.line, line, "{src:?}: {e}");
            assert!(e.message.contains(needle), "{src:?}: {e}");
            assert!(e.message.contains("LuaJIT can't"), "{src:?}: {e}");
        }
    }

    #[test]
    fn accepts_operators_both_vms_read() {
        jit_ok("if a ~= b and a <= b and a >= b and a < b and a > b then end\n");
        jit_ok("x = a / b; x /= 2; x = #t .. s\n");
        jit_ok("x = bit.band(a, b) % 3; y = a <const_b and c> d\n");
    }

    #[test]
    fn does_not_flag_lua55_operators_inside_strings_and_comments() {
        jit_ok("s = \"a // b & c | d ~ e << f >> g <const>\"\n");
        jit_ok("x = 1 -- a // b & c | ~d\n");
        jit_ok("--[[\na << b\n]]\ns = [[ x >> y <close> ]]\n");
    }

    #[test]
    fn reports_a_non_ascii_identifier_on_its_line() {
        let e = jit_err("local x = 1\nlocal caf\u{e9} = 2\n");
        assert_eq!(e.line, 2, "{e}");
        assert!(e.message.contains("non-ASCII"), "{e}");
    }

    #[test]
    fn counts_lines_inside_long_strings_and_comments() {
        let e = jit_err("s = [[\na\nb]]\n--[==[\nc\n]==]\nx = 1LL\n");
        assert_eq!(e.line, 7, "{e}");
    }

    #[test]
    fn does_not_flag_luajit_syntax_inside_strings_and_comments() {
        jit_ok("s = \"1LL 0b1 caf\u{e9}\"\n");
        jit_ok("s = '2ULL \\' 3i'\n");
        jit_ok("s = \"a\\\n0b1\"\n");
        jit_ok("s = [[\n1LL\n0b1 caf\u{e9}]]\n");
        jit_ok("s = [==[ ]] 1LL ]==]\n");
        jit_ok("x = 1 -- 1LL 0b1 caf\u{e9}\n");
        jit_ok("--[[\n1LL\ncaf\u{e9}\n]]\nx = 1\n");
    }

    #[test]
    fn accepts_numbers_both_vms_read() {
        jit_ok("a = {1, 1.5, .5, 3., 1e10, 1E-3, 2.5e+2, 0xff, 0XBEEF, 0x1p4, 0x.8P-1}\n");
        jit_ok("x1ll = 1; y_0b1 = 2; i = x1ll + y_0b1\n");
        jit_ok("s = 1 .. 2\nt = a.b0LL\n");
    }

    #[test]
    fn lua55_games_are_not_checked() {
        assert_eq!(pp("x = 1LL\n"), "x = 1LL\n");
        assert_eq!(pp("x = 0b1\n"), "x = 0b1\n");
        assert_eq!(pp("caf\u{e9} = 1\n"), "caf\u{e9} = 1\n");
    }

    #[test]
    fn a_luajit_game_still_gets_the_rewrite_and_prefix_strip() {
        let out = preprocess("\u{feff}#!lua\nx += 1\n".as_bytes(), LuaVm::Luajit).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "\nx = x + (1)\n");
    }

    #[test]
    fn rewrites_basic_arithmetic_compounds() {
        assert_eq!(pp("x += 1\n"), "x = x + (1)\n");
        assert_eq!(pp("x -= 2\n"), "x = x - (2)\n");
        assert_eq!(pp("x *= 3\n"), "x = x * (3)\n");
        assert_eq!(pp("x /= 4\n"), "x = x / (4)\n");
        assert_eq!(pp("x %= 5\n"), "x = x % (5)\n");
    }

    #[test]
    fn preserves_indentation() {
        assert_eq!(pp("  x += 1\n"), "  x = x + (1)\n");
        assert_eq!(pp("\tx += 1\n"), "\tx = x + (1)\n");
    }

    #[test]
    fn handles_dotted_and_indexed_lhs() {
        assert_eq!(pp("t.score += 10\n"), "t.score = t.score + (10)\n");
        assert_eq!(pp("a[1] += 5\n"), "a[1] = a[1] + (5)\n");
        assert_eq!(pp("a[i].x += dt\n"), "a[i].x = a[i].x + (dt)\n");
    }

    #[test]
    fn keeps_trailing_short_comment_outside_parens() {
        assert_eq!(pp("x += 1 -- bump\n"), "x = x + (1) -- bump\n");
        assert_eq!(
            pp("x += 1  -- two spaces\n"),
            "x = x + (1)  -- two spaces\n"
        );
    }

    #[test]
    fn rhs_can_be_a_full_expression() {
        assert_eq!(pp("x += a + b * c\n"), "x = x + (a + b * c)\n");
        // Wrapping in parens prevents precedence surprises.
        assert_eq!(pp("x *= a + b\n"), "x = x * (a + b)\n");
    }

    #[test]
    fn does_not_rewrite_inside_short_string() {
        // The += sits in a string literal on the LEFT of an assignment;
        // not a compound assignment statement at all.
        assert_eq!(pp("s = \"x += 1\"\n"), "s = \"x += 1\"\n");
    }

    #[test]
    fn does_not_rewrite_inside_block_comment() {
        let input = "--[[\nx += 1\n]]\ny = 0\n";
        let expected = "--[[\nx += 1\n]]\ny = 0\n";
        assert_eq!(pp(input), expected);
    }

    #[test]
    fn does_not_rewrite_inside_long_string() {
        let input = "s = [[\nx += 1\n]]\n";
        assert_eq!(pp(input), input);
    }

    #[test]
    fn does_not_rewrite_when_compound_is_not_at_statement_position() {
        // `if cond then x += 1 end` is not a line-anchored compound
        // statement; we leave it for the user to write longhand.
        assert_eq!(pp("if c then x += 1 end\n"), "if c then x += 1 end\n");
    }

    #[test]
    fn refuses_when_rhs_contains_long_string_opener() {
        // Splicing `[[...]]` inside generated parens could change parse.
        assert_eq!(pp("s += [[hi]]\n"), "s += [[hi]]\n");
    }

    #[test]
    fn long_block_comment_with_levels_resumes_code_after_close() {
        let input = "--[==[\nx += 1\n]==]\ny += 1\n";
        let expected = "--[==[\nx += 1\n]==]\ny = y + (1)\n";
        assert_eq!(pp(input), expected);
    }

    #[test]
    fn pass_through_on_invalid_utf8() {
        let bad = vec![b'x', b' ', b'+', b'=', b' ', 0xff, b'\n'];
        // Not valid UTF-8 → preprocessor returns input unchanged.
        assert_eq!(preprocess(&bad, LuaVm::Lua55).unwrap(), bad);
    }

    #[test]
    fn preserves_crlf_line_endings() {
        assert_eq!(pp("x += 1\r\n"), "x = x + (1)\r\n");
    }

    #[test]
    fn strips_leading_utf8_bom() {
        assert_eq!(pp("\u{feff}x = 1\n"), "x = 1\n");
    }

    #[test]
    fn blanks_a_hash_first_line_keeping_its_newline() {
        // The newline stays so every later line keeps its line number.
        assert_eq!(pp("#!/usr/bin/env lua\nx = 1\n"), "\nx = 1\n");
        assert_eq!(pp("# comment\r\nx = 1\r\n"), "\r\nx = 1\r\n");
        assert_eq!(pp("#!lua"), "");
    }

    #[test]
    fn strips_a_bom_then_a_hash_first_line() {
        assert_eq!(
            pp("\u{feff}#!/usr/bin/env lua\nx += 1\n"),
            "\nx = x + (1)\n"
        );
    }

    #[test]
    fn only_the_first_line_is_a_hash_line() {
        assert_eq!(pp("x = 1\n#t\n"), "x = 1\n#t\n");
        assert_eq!(pp(" #!x\n"), " #!x\n");
    }

    #[test]
    fn empty_rhs_is_left_alone() {
        // `x +=` with nothing after — let the Lua parser error rather
        // than emit a malformed `x = x + ()`.
        assert_eq!(pp("x +=\n"), "x +=\n");
    }
}

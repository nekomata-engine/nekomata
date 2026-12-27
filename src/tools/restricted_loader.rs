//! The restricted file loader (ADR 0014): reads a plain-data Lua file
//! without running it. A file is one `return { ... }` table constructor
//! whose values are literals (numbers, strings, booleans) or nested tables
//! of the same; comments are allowed. Instrument, song and pattern files ([`read`])
//! may also use `synth.<CONST>`, `require("instruments.<name>")` and
//! `require("words.<name>")`; animation files ([`read_plain`]) may not. A
//! word file ([`read_word`]) returns one string. Anything else (arithmetic, a local, a
//! loop, a call) becomes a reason string, never a crash, so an editor opens
//! the file read-only instead of flattening what the user wrote on save.

use crate::anim::Number;

/// What a file returned, as plain data. A table keeps its entries in the
/// order the file wrote them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Data {
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Table(Vec<(Data, Data)>),
    /// `require("instruments.<name>")`: a link to an instrument file, by name.
    InstrumentLink(String),
    /// `require("words.<name>")`: a link to a word file, by name.
    WordLink(String),
}

impl Data {
    /// The value as Lua holds a number, integer or float; `None` when it
    /// isn't a number.
    pub(crate) fn number(&self) -> Option<Number> {
        match *self {
            Data::Int(i) => Some(Number::Integer(i)),
            Data::Num(n) => Some(Number::Float(n)),
            _ => None,
        }
    }

    /// The value as a float, whether the file wrote an integer or not;
    /// `None` when it isn't a number.
    pub(crate) fn float(&self) -> Option<f64> {
        match *self {
            Data::Int(i) => Some(i as f64),
            Data::Num(n) => Some(n),
            _ => None,
        }
    }

    /// Whether the value is the table key `name`.
    pub(crate) fn is_key(&self, name: &str) -> bool {
        matches!(self, Data::Str(k) if k == name)
    }
}

/// Deepest table nesting accepted.
const MAX_DEPTH: usize = 16;

/// Lua's reserved words: never a field name, never a value but `true` and
/// `false`.
pub(crate) const KEYWORDS: [&str; 22] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// What a file may use beyond literals and tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialect {
    /// Instrument, song and pattern files: synth constants and links too.
    Synth,
    /// A patch file from before instruments ([`read_patch_file`]): as
    /// [`Dialect::Synth`], and the retired waveform constants too.
    Instrument,
    /// Literals and tables only.
    Plain,
}

/// Reads an instrument, song or pattern file's `text` as [`Data`]: the table the file
/// returns, or why the file isn't plain data. Synth constants and
/// `require("instruments.<name>")` are allowed.
pub(crate) fn read(text: &str) -> Result<Data, String> {
    parse(text, Dialect::Synth)
}

/// Reads a patch file from before instruments as [`Data`]: as [`read`],
/// and `synth.SINE`, `synth.SAW` and the other retired waveform constants
/// read as the numbers they were ([`crate::audio_engine::RETIRED_WAVEFORMS`]).
pub(crate) fn read_patch_file(text: &str) -> Result<Data, String> {
    parse(text, Dialect::Instrument)
}

/// Reads a word file's `text`: the one string it returns, or why it isn't
/// plain data.
pub(crate) fn read_word(text: &str) -> Result<String, String> {
    let mut p = Parser {
        toks: lex(text)?,
        at: 0,
        dialect: Dialect::Plain,
    };
    if p.tok() == &Tok::Eof {
        return Err("it returns nothing; a word file must return a string".into());
    }
    if p.tok() != &Tok::Name("return".into()) {
        return Err(p.unexpected());
    }
    p.bump();
    let value = p.value(0)?;
    if p.tok() == &Tok::Sym(';') {
        p.bump();
    }
    if p.tok() != &Tok::Eof {
        return Err(p.unexpected());
    }
    match value {
        Data::Str(word) => Ok(word),
        _ => Err("it doesn't return a string".into()),
    }
}

/// Reads `text` as [`Data`] made of literals and tables only: no synth
/// constants, no `require`. An animation file is read this way.
pub(crate) fn read_plain(text: &str) -> Result<Data, String> {
    parse(text, Dialect::Plain)
}

fn parse(text: &str, dialect: Dialect) -> Result<Data, String> {
    let mut p = Parser {
        toks: lex(text)?,
        at: 0,
        dialect,
    };
    if p.tok() == &Tok::Eof {
        return Err("it returns nothing; a file must return a table".into());
    }
    if p.tok() != &Tok::Name("return".into()) {
        return Err(p.unexpected());
    }
    p.bump();
    if p.tok() == &Tok::Eof {
        return Err("it returns nothing; a file must return a table".into());
    }
    if p.tok() != &Tok::Sym('{') {
        p.value(0)?;
        return Err("it doesn't return a table".into());
    }
    let data = p.table(0)?;
    if p.tok() == &Tok::Sym(';') {
        p.bump();
    }
    if p.tok() != &Tok::Eof {
        return Err(p.unexpected());
    }
    Ok(data)
}

/// A Lua name (`[A-Za-z_][A-Za-z0-9_]*`, not a keyword): usable as a bare
/// table key.
pub(crate) fn is_lua_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&name)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    /// A number literal and its source text.
    Num(Data, String),
    Str(String),
    /// Punctuation the grammar uses: `{ } [ ] ( ) = , ; . -`.
    Sym(char),
    /// Anything else (an operator, a stray character).
    Other(String),
    Eof,
}

impl Tok {
    fn text(&self) -> String {
        match self {
            Tok::Name(s) | Tok::Num(_, s) | Tok::Other(s) => s.clone(),
            Tok::Str(s) => format!("{s:?}"),
            Tok::Sym(c) => c.to_string(),
            Tok::Eof => String::new(),
        }
    }
}

struct Parser {
    /// Every token with its line; the last is [`Tok::Eof`].
    toks: Vec<(Tok, usize)>,
    at: usize,
    dialect: Dialect,
}

impl Parser {
    fn tok(&self) -> &Tok {
        &self.toks[self.at].0
    }

    fn peek(&self) -> &Tok {
        &self.toks[(self.at + 1).min(self.toks.len() - 1)].0
    }

    fn bump(&mut self) {
        self.at = (self.at + 1).min(self.toks.len() - 1);
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.tok() != &Tok::Sym(c) {
            return Err(self.unexpected());
        }
        self.bump();
        Ok(())
    }

    /// Why the current token can't be here.
    fn unexpected(&self) -> String {
        let (tok, line) = &self.toks[self.at];
        match tok {
            Tok::Eof => "it ends before its table does".into(),
            Tok::Name(n) if !KEYWORDS.contains(&n.as_str()) => match self.dialect {
                Dialect::Synth | Dialect::Instrument => format!(
                    "it uses `{n}`; only synth constants and require(\"instruments.<name>\") are allowed"
                ),
                Dialect::Plain => format!("it uses `{n}`; only plain data is allowed"),
            },
            t => format!("`{}` on line {line} isn't plain data", t.text()),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Data, String> {
        let value = match self.tok().clone() {
            Tok::Num(d, _) => d,
            Tok::Sym('-') => {
                self.bump();
                match self.tok().clone() {
                    Tok::Num(Data::Int(i), _) => i
                        .checked_neg()
                        .map(Data::Int)
                        .unwrap_or(Data::Num(-(i as f64))),
                    Tok::Num(Data::Num(n), _) => Data::Num(-n),
                    _ => return Err(self.unexpected()),
                }
            }
            Tok::Str(s) => Data::Str(s),
            Tok::Name(n) if n == "true" || n == "false" => Data::Bool(n == "true"),
            Tok::Name(n) if n == "synth" && self.dialect != Dialect::Plain => {
                self.bump();
                self.expect('.')?;
                let Tok::Name(key) = self.tok().clone() else {
                    return Err(self.unexpected());
                };
                let waveform = || {
                    crate::audio_engine::RETIRED_WAVEFORMS
                        .iter()
                        .find(|(name, _)| *name == key)
                        .map(|(_, v)| Data::Int((*v).into()))
                };
                let legacy = if self.dialect == Dialect::Instrument {
                    waveform()
                } else {
                    None
                };
                legacy.or_else(|| synth_constant(&key)).ok_or_else(|| {
                    if waveform().is_some() {
                        format!(
                            "it uses `synth.{key}`, a waveform from before instruments; {}",
                            crate::audio_engine::MIGRATE_HINT
                        )
                    } else {
                        format!("it uses `synth.{key}`; only synth constants are allowed")
                    }
                })?
            }
            Tok::Name(n) if n == "require" && self.dialect != Dialect::Plain => {
                self.bump();
                let paren = self.tok() == &Tok::Sym('(');
                if paren {
                    self.bump();
                }
                let Tok::Str(module) = self.tok().clone() else {
                    return Err(self.unexpected());
                };
                let link = if let Some(name) = module.strip_prefix("instruments.") {
                    Some((name, Data::InstrumentLink as fn(String) -> Data))
                } else {
                    module
                        .strip_prefix("words.")
                        .map(|name| (name, Data::WordLink as fn(String) -> Data))
                };
                let Some((name, link)) = link.filter(|(n, _)| super::editor_file::is_file_name(n))
                else {
                    if module.starts_with("patches.") {
                        return Err(format!(
                            "it requires \"{module}\", a patch file; {}",
                            crate::audio_engine::MIGRATE_HINT
                        ));
                    }
                    return Err(format!(
                        "it requires \"{module}\"; only require(\"instruments.<name>\") and require(\"words.<name>\") are allowed"
                    ));
                };
                if paren {
                    self.bump();
                    if self.tok() != &Tok::Sym(')') {
                        return Err(self.unexpected());
                    }
                }
                link(name.to_string())
            }
            Tok::Sym('{') => return self.table(depth + 1),
            _ => return Err(self.unexpected()),
        };
        self.bump();
        Ok(value)
    }

    fn table(&mut self, depth: usize) -> Result<Data, String> {
        if depth >= MAX_DEPTH {
            return Err("its tables nest too deeply to be plain data".into());
        }
        self.expect('{')?;
        let mut entries: Vec<(Data, Data)> = Vec::new();
        let mut index = 0;
        while self.tok() != &Tok::Sym('}') {
            let (key, value) = match self.tok().clone() {
                Tok::Sym('[') => {
                    self.bump();
                    let key = self.value(depth)?;
                    self.expect(']')?;
                    self.expect('=')?;
                    (key, self.value(depth)?)
                }
                Tok::Name(n) if self.peek() == &Tok::Sym('=') => {
                    if KEYWORDS.contains(&n.as_str()) {
                        return Err(self.unexpected());
                    }
                    self.bump();
                    self.bump();
                    (Data::Str(n), self.value(depth)?)
                }
                _ => {
                    index += 1;
                    (Data::Int(index), self.value(depth)?)
                }
            };
            let key = match key {
                // Lua files an integral float key under the integer.
                Data::Num(n) if n.fract() == 0.0 && n.abs() < 2f64.powi(63) => Data::Int(n as i64),
                k => k,
            };
            if entries.iter().any(|(k, _)| *k == key) {
                let name = match &key {
                    Data::Str(s) => s.clone(),
                    Data::Int(i) => format!("[{i}]"),
                    other => format!("{other:?}"),
                };
                return Err(format!("it sets `{name}` twice"));
            }
            entries.push((key, value));
            match self.tok() {
                Tok::Sym(',') | Tok::Sym(';') => self.bump(),
                Tok::Sym('}') => {}
                _ => return Err(self.unexpected()),
            }
        }
        self.bump();
        Ok(Data::Table(entries))
    }
}

/// A `synth.<key>` constant's value: any constant the game's `synth`
/// table has ([`crate::api::synth_constants`], and `synth.FOREVER`).
fn synth_constant(key: &str) -> Option<Data> {
    let (forever, ms) = crate::modulator::FOREVER;
    if key == forever {
        return Some(Data::Num(f64::from(ms)));
    }
    crate::api::synth_constants()
        .find(|(n, _)| *n == key)
        .map(|(_, v)| Data::Int(v.into()))
}

/// Splits `text` into tokens, each with its line, ending in [`Tok::Eof`].
fn lex(text: &str) -> Result<Vec<(Tok, usize)>, String> {
    let mut lx = Lexer {
        s: text.as_bytes(),
        text,
        pos: 0,
        line: 1,
    };
    let mut toks = Vec::new();
    loop {
        lx.skip_space()?;
        let line = lx.line;
        let tok = lx.token()?;
        // The editors draw what a file holds, and raylib takes no zero byte.
        if let Tok::Str(s) | Tok::Other(s) = &tok
            && s.contains('\0')
        {
            return Err(format!(
                "it holds a zero byte on line {line}, which the editors can't show"
            ));
        }
        let end = tok == Tok::Eof;
        toks.push((tok, line));
        if end {
            return Ok(toks);
        }
    }
}

struct Lexer<'a> {
    s: &'a [u8],
    text: &'a str,
    pos: usize,
    line: usize,
}

impl Lexer<'_> {
    fn at(&self, offset: usize) -> u8 {
        self.s.get(self.pos + offset).copied().unwrap_or(0)
    }

    /// Skips whitespace and comments.
    fn skip_space(&mut self) -> Result<(), String> {
        loop {
            match self.at(0) {
                b' ' | b'\t' | b'\r' | 0x0b | 0x0c => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    self.line += 1;
                }
                b'-' if self.at(1) == b'-' => {
                    self.pos += 2;
                    if let Some(level) = self.long_open() {
                        self.long_body(level)?;
                    } else {
                        while self.pos < self.s.len() && self.at(0) != b'\n' {
                            self.pos += 1;
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    /// At `[[` or `[=*[`: steps past it and returns the number of `=`.
    fn long_open(&mut self) -> Option<usize> {
        if self.at(0) != b'[' {
            return None;
        }
        let mut level = 0;
        while self.at(1 + level) == b'=' {
            level += 1;
        }
        if self.at(1 + level) != b'[' {
            return None;
        }
        self.pos += level + 2;
        Some(level)
    }

    /// The body of a long string or comment, up to its closing bracket.
    fn long_body(&mut self, level: usize) -> Result<String, String> {
        let start_line = self.line;
        // A newline right after the opening bracket isn't part of it.
        if self.at(0) == b'\r' {
            self.pos += 1;
        }
        if self.at(0) == b'\n' {
            self.pos += 1;
            self.line += 1;
        }
        let close = format!("]{}]", "=".repeat(level));
        let Some(len) = self.text[self.pos..].find(&close) else {
            return Err(format!(
                "a long string or comment on line {start_line} never ends"
            ));
        };
        let body = &self.text[self.pos..self.pos + len];
        self.line += body.matches('\n').count();
        self.pos += len + close.len();
        Ok(body.to_string())
    }

    fn token(&mut self) -> Result<Tok, String> {
        let c = self.at(0);
        if self.pos >= self.s.len() {
            return Ok(Tok::Eof);
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = self.pos;
            while self.at(0).is_ascii_alphanumeric() || self.at(0) == b'_' {
                self.pos += 1;
            }
            return Ok(Tok::Name(self.text[start..self.pos].to_string()));
        }
        if c.is_ascii_digit() || (c == b'.' && self.at(1).is_ascii_digit()) {
            return self.number();
        }
        if c == b'"' || c == b'\'' {
            return self.short_string(c);
        }
        if let Some(level) = self.long_open() {
            return self.long_body(level).map(Tok::Str);
        }
        let two = &self.s[self.pos..(self.pos + 2).min(self.s.len())];
        if two == b"==" || two == b".." {
            self.pos += 2;
            return Ok(Tok::Other(String::from_utf8_lossy(two).into_owned()));
        }
        if b"{}[]()=,;.-".contains(&c) {
            self.pos += 1;
            return Ok(Tok::Sym(c as char));
        }
        let ch = self.text[self.pos..].chars().next().unwrap_or('?');
        self.pos += ch.len_utf8();
        Ok(Tok::Other(ch.to_string()))
    }

    fn number(&mut self) -> Result<Tok, String> {
        let start = self.pos;
        let malformed = |s: &str, line| format!("`{s}` on line {line} isn't a number");
        let data = if self.at(0) == b'0' && matches!(self.at(1), b'x' | b'X') {
            self.pos += 2;
            while self.at(0).is_ascii_hexdigit() {
                self.pos += 1;
            }
            let digits = &self.text[start + 2..self.pos];
            u64::from_str_radix(digits, 16)
                .map(|v| Data::Int(v as i64))
                .map_err(|_| malformed(&self.text[start..self.pos], self.line))?
        } else {
            while self.at(0).is_ascii_digit() {
                self.pos += 1;
            }
            let mut float = false;
            if self.at(0) == b'.' {
                float = true;
                self.pos += 1;
                while self.at(0).is_ascii_digit() {
                    self.pos += 1;
                }
            }
            if matches!(self.at(0), b'e' | b'E') {
                float = true;
                self.pos += 1;
                if matches!(self.at(0), b'+' | b'-') {
                    self.pos += 1;
                }
                while self.at(0).is_ascii_digit() {
                    self.pos += 1;
                }
            }
            let src = &self.text[start..self.pos];
            match src.parse::<i64>() {
                Ok(i) if !float => Data::Int(i),
                _ => Data::Num(src.parse::<f64>().map_err(|_| malformed(src, self.line))?),
            }
        };
        if self.at(0).is_ascii_alphanumeric() || matches!(self.at(0), b'_' | b'.') {
            while self.at(0).is_ascii_alphanumeric() || matches!(self.at(0), b'_' | b'.') {
                self.pos += 1;
            }
            return Err(malformed(&self.text[start..self.pos], self.line));
        }
        Ok(Tok::Num(data, self.text[start..self.pos].to_string()))
    }

    fn short_string(&mut self, quote: u8) -> Result<Tok, String> {
        let line = self.line;
        let unfinished = || format!("a string on line {line} never ends");
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            if self.pos >= self.s.len() {
                return Err(unfinished());
            }
            let c = self.at(0);
            self.pos += 1;
            match c {
                b'\n' => return Err(unfinished()),
                c if c == quote => break,
                b'\\' => {
                    let e = self.at(0);
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'a' => out.push(0x07),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'v' => out.push(0x0b),
                        b'\\' | b'"' | b'\'' => out.push(e),
                        b'\n' => {
                            self.line += 1;
                            out.push(b'\n');
                        }
                        b'x' if self.at(0).is_ascii_hexdigit()
                            && self.at(1).is_ascii_hexdigit() =>
                        {
                            let hex = &self.text[self.pos..self.pos + 2];
                            out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
                            self.pos += 2;
                        }
                        d if d.is_ascii_digit() => {
                            let mut v = u32::from(d - b'0');
                            for _ in 0..2 {
                                if !self.at(0).is_ascii_digit() {
                                    break;
                                }
                                v = v * 10 + u32::from(self.at(0) - b'0');
                                self.pos += 1;
                            }
                            let byte = u8::try_from(v)
                                .map_err(|_| format!("`\\{v}` on line {line} is too large"))?;
                            out.push(byte);
                        }
                        _ => {
                            return Err(format!(
                                "a string on line {line} has an escape this editor can't read"
                            ));
                        }
                    }
                }
                c => out.push(c),
            }
        }
        Ok(Tok::Str(String::from_utf8_lossy(&out).into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_a_patch_file_says_how_to_migrate_it() {
        let reason = read(r#"return { bass = require("patches.bass") }"#).unwrap_err();
        assert!(
            reason.contains("patches.bass") && reason.contains("nekomata migrate"),
            "{reason}"
        );
    }

    #[test]
    fn a_waveform_constant_says_how_to_migrate() {
        for name in ["SINE", "SAW", "SQUARE", "NOISE", "TRIANGLE"] {
            let reason = read(&format!("return {{ wave = synth.{name} }}")).unwrap_err();
            assert!(
                reason.contains(&format!("synth.{name}")) && reason.contains("nekomata migrate"),
                "{reason}"
            );
        }
    }

    #[test]
    fn require_of_an_instrument_resolves_to_a_link() {
        let data = read(r#"return { bass = require("instruments.bass") }"#).unwrap();
        assert_eq!(
            data,
            Data::Table(vec![(
                Data::Str("bass".into()),
                Data::InstrumentLink("bass".into())
            )])
        );
    }

    #[test]
    fn require_of_a_word_resolves_to_a_link() {
        let data = read(r#"return { words = { require("words.hello"), "00ff" } }"#).unwrap();
        assert_eq!(
            data,
            Data::Table(vec![(
                Data::Str("words".into()),
                Data::Table(vec![
                    (Data::Int(1), Data::WordLink("hello".into())),
                    (Data::Int(2), Data::Str("00ff".into())),
                ])
            )])
        );
    }

    #[test]
    fn a_word_file_reads_as_its_string() {
        assert_eq!(
            read_word("-- Word file\nreturn \"a0ff\"\n"),
            Ok("a0ff".to_string())
        );
        assert_eq!(
            read_word("return { 1 }"),
            Err("it doesn't return a string".to_string())
        );
        assert_eq!(
            read_word("return 'a' .. 'b'"),
            Err("`..` on line 1 isn't plain data".to_string())
        );
    }

    #[test]
    fn any_other_global_call_is_refused_with_a_reason() {
        let reason = read(r#"print("hi") return {}"#).unwrap_err();
        assert_eq!(
            reason,
            "it uses `print`; only synth constants and require(\"instruments.<name>\") are allowed"
        );
    }

    #[test]
    fn requiring_anything_but_a_patch_is_refused_with_a_reason() {
        let reason = read(r#"return require("player")"#).unwrap_err();
        assert_eq!(
            reason,
            "it requires \"player\"; only require(\"instruments.<name>\") and require(\"words.<name>\") are allowed"
        );
    }

    #[test]
    fn calling_the_synth_api_is_refused_with_a_reason() {
        let reason = read(r#"return { synth.sfx({}) }"#).unwrap_err();
        assert_eq!(
            reason,
            "it uses `synth.sfx`; only synth constants are allowed"
        );
    }

    #[test]
    fn synth_constants_are_available() {
        let data = read("return { model = synth.CHIPTUNE, shape = synth.ADSR }").unwrap();
        let Data::Table(entries) = data else {
            panic!("expected a table, got {data:?}");
        };
        assert!(entries.contains(&(Data::Str("model".into()), Data::Int(21))));
        assert!(entries.contains(&(Data::Str("shape".into()), Data::Int(1))));
        assert_eq!(entries.len(), 2);
    }

    /// Every integer constant on the live `synth` table reads as its value,
    /// so an instrument file can use any constant a game can.
    #[test]
    fn every_constant_of_the_synth_table_is_readable() {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let synth: mlua::Table = lua.globals().get("synth").unwrap();
        let mut seen = 0;
        for pair in synth.pairs::<String, mlua::Value>() {
            let (name, value) = pair.unwrap();
            let mlua::Value::Integer(v) = value else {
                continue;
            };
            assert_eq!(
                read(&format!("return {{ synth.{name} }}")),
                Ok(Data::Table(vec![(Data::Int(1), Data::Int(v))])),
                "synth.{name}"
            );
            seen += 1;
        }
        assert!(seen > 40, "only {seen} constants");
    }

    #[test]
    fn a_function_value_is_not_plain_data() {
        let reason = read("return { f = function() end }").unwrap_err();
        assert_eq!(reason, "`function` on line 1 isn't plain data");
    }

    #[test]
    fn a_loop_that_never_ends_is_not_run() {
        let reason = read("while true do end").unwrap_err();
        assert_eq!(reason, "`while` on line 1 isn't plain data");
    }

    #[test]
    fn a_syntax_error_is_a_reason_not_a_crash() {
        assert!(read("return {").is_err());
    }

    #[test]
    fn returning_nothing_is_a_reason() {
        let reason = read("-- only a comment\n").unwrap_err();
        assert_eq!(reason, "it returns nothing; a file must return a table");
    }

    #[test]
    fn arithmetic_is_not_plain_data() {
        let reason = read("return { freq = 220*2 }").unwrap_err();
        assert_eq!(reason, "`*` on line 1 isn't plain data");
    }

    #[test]
    fn a_local_is_not_plain_data() {
        let reason = read("local f = 220\nreturn { freq = f }").unwrap_err();
        assert_eq!(reason, "`local` on line 1 isn't plain data");
    }

    #[test]
    fn a_loop_is_not_plain_data() {
        let reason = read("for i = 1, 3 do end\nreturn {}").unwrap_err();
        assert_eq!(reason, "`for` on line 1 isn't plain data");
    }

    #[test]
    fn a_function_call_is_not_plain_data() {
        let reason = read("return {\n  freq = tonumber(\"220\"),\n}").unwrap_err();
        assert_eq!(
            reason,
            "it uses `tonumber`; only synth constants and require(\"instruments.<name>\") are allowed"
        );
    }

    #[test]
    fn literals_comments_and_nested_tables_are_plain_data() {
        let text = r#"-- header
--[[ a block
comment ]]
return {
  a = -1.5, b = 0x10; ["c d"] = 'it\'s', e = true,
  f = { 1, -2, synth.DRUM }, -- trailing
  g = require 'instruments.lead',
  h = [[long]],
}
"#;
        let data = read(text).unwrap();
        assert_eq!(
            data,
            Data::Table(vec![
                (Data::Str("a".into()), Data::Num(-1.5)),
                (Data::Str("b".into()), Data::Int(16)),
                (Data::Str("c d".into()), Data::Str("it's".into())),
                (Data::Str("e".into()), Data::Bool(true)),
                (
                    Data::Str("f".into()),
                    Data::Table(vec![
                        (Data::Int(1), Data::Int(1)),
                        (Data::Int(2), Data::Int(-2)),
                        (Data::Int(3), Data::Int(2)),
                    ])
                ),
                (Data::Str("g".into()), Data::InstrumentLink("lead".into())),
                (Data::Str("h".into()), Data::Str("long".into())),
            ])
        );
    }

    #[test]
    fn plain_data_has_no_synth_constants_or_require() {
        assert_eq!(
            read_plain("return { wave = synth.SQUARE }").unwrap_err(),
            "it uses `synth`; only plain data is allowed"
        );
        assert_eq!(
            read_plain(r#"return { bass = require("instruments.bass") }"#).unwrap_err(),
            "it uses `require`; only plain data is allowed"
        );
        assert_eq!(
            read_plain("return { n = tonumber(\"1\") }").unwrap_err(),
            "it uses `tonumber`; only plain data is allowed"
        );
    }

    #[test]
    fn plain_data_reads_literals_and_nested_tables() {
        let data = read_plain("-- c\nreturn { a = { 1, 'x' }, b = true }").unwrap();
        assert_eq!(
            data,
            Data::Table(vec![
                (
                    Data::Str("a".into()),
                    Data::Table(vec![
                        (Data::Int(1), Data::Int(1)),
                        (Data::Int(2), Data::Str("x".into())),
                    ])
                ),
                (Data::Str("b".into()), Data::Bool(true)),
            ])
        );
    }

    #[test]
    fn a_key_set_twice_is_refused() {
        let reason = read("return { freq = 1, freq = 2 }").unwrap_err();
        assert_eq!(reason, "it sets `freq` twice");
    }

    /// The editors show a file's names, strings and errors, and raylib takes
    /// no zero byte.
    #[test]
    fn a_zero_byte_is_refused_with_a_reason() {
        for text in [
            r#"return { event = "a\0b" }"#,
            r#"return { ["a\x00b"] = 1 }"#,
            "return {\n\n event = [[a\0b]] }",
            "return { \0 }",
        ] {
            let line = if text.contains('\n') { 3 } else { 1 };
            assert_eq!(
                read_plain(text).unwrap_err(),
                format!("it holds a zero byte on line {line}, which the editors can't show"),
                "{text:?}"
            );
        }
    }
}

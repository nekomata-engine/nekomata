//! The manual's cheatsheet, made from `meta/nekomata.lua`. `just cheatsheet`
//! writes it, and a test fails while it's out of date. Only tests build this:
//! a game or a project never needs it.
//!
//! What becomes what is in `meta/README.md`, "The cheatsheet". Anything in the
//! meta file that this can't place is a mistake it reports, so nothing is
//! left out unseen.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The file with the cheatsheet: its first code block under the heading
/// "Cheatsheet" (of any level) is the generated part.
const CHEATSHEET_FILE: &str = "manual/cheatsheet.md";

/// The longest note, in characters: it stands on the line of its function.
const NOTE_LIMIT: usize = 100;

/// From how many names on `KEY_A .. KEY_Z` stands for all of them.
const RANGE: usize = 10;

/// A `---@field`, `---@param` or `---@return` line.
#[derive(Default)]
struct Entry {
    /// With the `?` of an optional one.
    name: String,
    ty: String,
    note: String,
}

struct Class {
    name: String,
    parent: Option<String>,
    note: String,
    fields: Vec<Entry>,
    owner: Owner,
}

/// What a class describes.
enum Owner {
    /// An engine table, such as `gfx`: its fields are constants.
    Table(String),
    /// What a function returns, by the name of the local its methods are on.
    Object(String),
    /// A plain table that a function takes or gives, such as its options.
    Plain,
}

enum Item {
    Function {
        name: String,
        args: String,
        note: String,
        params: Vec<Entry>,
        returns: Vec<Entry>,
    },
    Class(Class),
    /// An engine table without a class.
    Table {
        name: String,
        note: String,
    },
    Constant {
        name: String,
        note: String,
    },
}

struct Group {
    title: String,
    items: Vec<Item>,
}

/// The annotations read since the last blank line.
#[derive(Default)]
struct Pending {
    line: usize,
    comment: Vec<String>,
    fields: Vec<Entry>,
    params: Vec<Entry>,
    returns: Vec<Entry>,
    class: Option<(String, Option<String>)>,
    alias: bool,
}

/// The cheatsheet's text for a meta file, or everything that is wrong with it.
fn cheatsheet(meta: &str) -> Result<String, String> {
    let mut problems = Vec::new();
    let groups = parse(meta, &mut problems);
    let text = render(&groups, &mut problems);
    if problems.is_empty() {
        Ok(text)
    } else {
        Err(problems.join("\n"))
    }
}

/// A function that a meta file declares.
pub(crate) struct Function {
    /// As declared: `gfx.clear`, or `Timer:update` for a method.
    pub(crate) name: String,
    /// The function that returns a method's object, such as `util.timer`.
    pub(crate) made_by: Option<String>,
}

/// Every function of a meta file, in its order.
pub(crate) fn functions(meta: &str) -> Vec<Function> {
    let mut problems = Vec::new();
    let groups = parse(meta, &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let items = || groups.iter().flat_map(|g| &g.items);
    let made_by = |name: &str| {
        let (object, _) = name.split_once(':')?;
        let class = items().find_map(|item| match item {
            Item::Class(c) if matches!(&c.owner, Owner::Object(local) if local == object) => {
                Some(&c.name)
            }
            _ => None,
        })?;
        items().find_map(|item| match item {
            Item::Function { name, returns, .. } => returns
                .iter()
                .any(|r| {
                    classes_in(&r.ty, "")
                        .iter()
                        .any(|(found, _)| found == class)
                })
                .then(|| name.clone()),
            _ => None,
        })
    };
    items()
        .filter_map(|item| match item {
            Item::Function { name, .. } => Some(Function {
                name: name.clone(),
                made_by: made_by(name),
            }),
            _ => None,
        })
        .collect()
}

fn parse(meta: &str, problems: &mut Vec<String>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut tables: BTreeMap<String, String> = BTreeMap::new();
    let mut pending: Option<Pending> = None;
    for (i, line) in meta.lines().chain([""]).enumerate() {
        let number = i + 1;
        if let Some(title) = line.strip_prefix("-- ## ") {
            groups.push(Group {
                title: title.to_string(),
                items: Vec::new(),
            });
            continue;
        }
        let Some(group) = groups.last_mut() else {
            continue; // the file's header
        };
        if let Some(text) = line.strip_prefix("---") {
            let p = pending.get_or_insert_with(|| Pending {
                line: number,
                ..Pending::default()
            });
            if !annotation(text, p) {
                problems.push(format!("line {number}: can't read `{line}`"));
            }
            continue;
        }
        let p = pending.take();
        if line.is_empty() {
            let Some(p) = p else { continue };
            if let Some((name, parent)) = p.class {
                // Declared a second time to put some fields in another group.
                let owner = tables
                    .get(&name)
                    .cloned()
                    .map_or(Owner::Plain, Owner::Table);
                group.items.push(Item::Class(Class {
                    note: first_sentence(&p.comment),
                    fields: p.fields,
                    name,
                    parent,
                    owner,
                }));
            } else if !p.alias {
                problems.push(format!("line {}: a comment on nothing", p.line));
            }
            continue;
        }
        let p = p.unwrap_or_default();
        let note = first_sentence(&p.comment);
        if let Some((name, args)) = line
            .strip_prefix("function ")
            .and_then(|rest| rest.strip_suffix(") end")?.split_once('('))
        {
            group.items.push(Item::Function {
                name: name.to_string(),
                args: args.to_string(),
                note,
                params: p.params,
                returns: p.returns,
            });
        } else if let Some(name) = line.strip_suffix(" = {}") {
            let Some((class, parent)) = p.class else {
                group.items.push(Item::Table {
                    name: name.to_string(),
                    note,
                });
                continue;
            };
            let owner = match name.strip_prefix("local ") {
                Some(local) => Owner::Object(local.to_string()),
                None => {
                    tables.insert(class.clone(), name.to_string());
                    Owner::Table(name.to_string())
                }
            };
            group.items.push(Item::Class(Class {
                name: class,
                parent,
                note,
                fields: p.fields,
                owner,
            }));
        } else if let Some((name, _)) = line.split_once(" = ") {
            group.items.push(Item::Constant {
                name: name.to_string(),
                note,
            });
        } else {
            problems.push(format!("line {number}: can't read `{line}`"));
        }
    }
    groups
}

/// Takes in what follows `---` on a line. False for an annotation that isn't
/// known here.
fn annotation(text: &str, p: &mut Pending) -> bool {
    if text.starts_with('|') {
        return p.alias;
    }
    let Some(tag) = text.strip_prefix('@') else {
        p.comment.push(text.to_string());
        return true;
    };
    let (tag, rest) = tag.split_once(' ').unwrap_or((tag, ""));
    let rest = rest.trim();
    match tag {
        "class" => {
            let (name, parent) = match rest.split_once(':') {
                Some((name, parent)) => (name.trim(), Some(parent.trim().to_string())),
                None => (rest, None),
            };
            p.class = Some((name.to_string(), parent));
        }
        "alias" => p.alias = true,
        "field" => p.fields.push(named(rest)),
        "param" => p.params.push(named(rest)),
        "return" => {
            let (ty, _) = split_type(rest);
            p.returns.push(Entry {
                ty: ty.to_string(),
                ..Entry::default()
            });
        }
        _ => return false,
    }
    true
}

/// `name type  description`.
fn named(text: &str) -> Entry {
    let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
    let (ty, note) = split_type(rest.trim());
    // Some descriptions are only the constant's value.
    let note = if note.parse::<i64>().is_ok() {
        ""
    } else {
        note
    };
    Entry {
        name: name.to_string(),
        ty: ty.to_string(),
        note: first_sentence(&[note.to_string()]),
    }
}

/// Splits a type from the description after it. A type has spaces only
/// inside brackets and after the `:` of a `fun()`.
fn split_type(text: &str) -> (&str, &str) {
    let mut depth = 0;
    let mut last = ' ';
    for (i, c) in text.char_indices() {
        match c {
            '(' | '{' | '<' | '[' => depth += 1,
            ')' | '}' | '>' | ']' => depth -= 1,
            ' ' if depth == 0 && last != ':' => return (&text[..i], text[i..].trim()),
            _ => {}
        }
        last = c;
    }
    (text, "")
}

/// The first sentence of a comment, as plain text without its full stop.
fn first_sentence(comment: &[String]) -> String {
    let paragraph: Vec<&str> = comment
        .iter()
        .map(|line| line.trim())
        .take_while(|line| !line.is_empty() && !line.starts_with("```") && !line.starts_with("- "))
        .collect();
    let text = paragraph.join(" ").replace('`', "").replace("**", "");
    let mut end = text.len();
    for (i, _) in text.match_indices(". ") {
        let before = &text[..i];
        let ellipsis = before.ends_with("..") && !before.ends_with("...");
        if !ellipsis && !before.ends_with("e.g") && !before.ends_with("i.e") {
            end = i + 1;
            break;
        }
    }
    let sentence = &text[..end];
    let ellipsis = sentence.ends_with("...") && !sentence.ends_with("....");
    match sentence.strip_suffix('.') {
        Some(plain) if !ellipsis => plain.to_string(),
        _ => sentence.to_string(),
    }
}

/// Where a plain table's fields are: `options.fog` for the fog of
/// `gfx.tri_batch`'s options.
struct Place {
    path: String,
    /// The function that takes or gives it.
    function: Option<String>,
    /// Tables nearer to a function's arguments come first.
    order: usize,
}

/// Finds each class's place, from what functions take, or else return.
fn places(groups: &[Group]) -> BTreeMap<&str, Place> {
    let items = || groups.iter().flat_map(|g| &g.items);
    let classes: BTreeMap<&str, &Class> = items()
        .filter_map(|item| match item {
            Item::Class(c) if !matches!(c.owner, Owner::Table(_)) => Some((c.name.as_str(), c)),
            _ => None,
        })
        .collect();
    let mut places: BTreeMap<&str, Place> = BTreeMap::new();
    let mut queue: VecDeque<(&str, String, Option<String>)> = VecDeque::new();
    let look_in = |ty: &str, path: &str, function: &Option<String>, queue: &mut VecDeque<_>| {
        for (class, path) in classes_in(ty, path) {
            if let Some((&class, _)) = classes.get_key_value(class.as_str()) {
                queue.push_back((class, path, function.clone()));
            }
        }
    };
    for item in items() {
        if let Item::Function { name, params, .. } = item {
            for p in params {
                look_in(
                    &p.ty,
                    p.name.trim_end_matches('?'),
                    &Some(name.clone()),
                    &mut queue,
                );
            }
        }
    }
    for item in items() {
        if let Item::Function { name, returns, .. } = item {
            for r in returns {
                look_in(&r.ty, "", &Some(name.clone()), &mut queue);
            }
        }
    }
    // What no function names, such as the types of events.
    queue.extend(classes.keys().map(|&class| (class, String::new(), None)));
    while let Some((name, path, function)) = queue.pop_front() {
        if places.contains_key(name) {
            continue;
        }
        let class = classes[name];
        let path = match &class.owner {
            Owner::Object(local) => snake_case(local),
            _ if path.is_empty() => snake_case(name.rsplit('.').next().unwrap_or(name)),
            _ => path,
        };
        for f in class.fields.iter().rev() {
            // At the front, so a table's own tables follow it.
            let field = join(&path, f.name.trim_end_matches('?'));
            let mut inner = VecDeque::new();
            look_in(&f.ty, &field, &function, &mut inner);
            for found in inner.into_iter().rev() {
                queue.push_front(found);
            }
        }
        if let Some(parent) = &class.parent {
            let mut inner = VecDeque::new();
            look_in(parent, &path, &function, &mut inner);
            inner.into_iter().for_each(|p| queue.push_front(p));
        }
        let order = places.len();
        places.insert(
            name,
            Place {
                path,
                function,
                order,
            },
        );
    }
    places
}

/// The classes a type names, each with the path to one: `rows[n]` for a
/// `Nekomata.SongRow[]` in `rows`.
fn classes_in(ty: &str, path: &str) -> Vec<(String, String)> {
    let ty = ty.trim().trim_end_matches('?');
    let mut depth = 0;
    let mut from = 0;
    let mut parts = Vec::new();
    for (i, c) in ty.char_indices() {
        match c {
            '(' | '{' | '<' | '[' => depth += 1,
            ')' | '}' | '>' | ']' => depth -= 1,
            '|' if depth == 0 => {
                parts.push(&ty[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    if !parts.is_empty() {
        parts.push(&ty[from..]);
        return parts.iter().flat_map(|p| classes_in(p, path)).collect();
    }
    let under = |suffix: &str| match path {
        "" => String::new(),
        _ => format!("{path}{suffix}"),
    };
    if let Some(one) = ty.strip_suffix("[]") {
        classes_in(one, &under("[n]"))
    } else if let Some(one) = ty.strip_prefix("table<string,") {
        classes_in(one.trim_end_matches('>'), &under(".<name>"))
    } else if let Some(inner) = ty.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        classes_in(inner, path)
    } else {
        vec![(ty.to_string(), path.to_string())]
    }
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// A field's full name: `r.x`, and `step[1]` for the field `[1]`.
fn join(path: &str, field: &str) -> String {
    match field {
        "[integer]" => format!("{path}[n]"),
        _ if field.starts_with('[') => format!("{path}{field}"),
        _ => format!("{path}.{field}"),
    }
}

fn render(groups: &[Group], problems: &mut Vec<String>) -> String {
    let places = places(groups);
    let constants: BTreeSet<&str> = groups
        .iter()
        .flat_map(|g| &g.items)
        .filter_map(|item| match item {
            Item::Constant { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let mut sheet = Vec::new();
    for group in groups {
        if !sheet.is_empty() {
            sheet.push(String::new());
        }
        sheet.push(format!("-- {}", group.title));
        sheet.push(String::new());
        let mut lines = Lines {
            out: &mut sheet,
            run: Vec::new(),
            run_note: String::new(),
            problems,
        };
        let here: Vec<&str> = group
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Function { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        for item in &group.items {
            match item {
                Item::Function {
                    name,
                    args,
                    note,
                    params,
                    ..
                } => {
                    let args: Vec<String> = args
                        .split(", ")
                        .map(|arg| {
                            let optional =
                                params.iter().any(|p| p.name.strip_suffix('?') == Some(arg));
                            format!("{arg}{}", if optional { "?" } else { "" })
                        })
                        .collect();
                    let name = method(name);
                    if note.is_empty() {
                        lines.problems.push(format!("{name}: needs a comment"));
                    }
                    lines.line(&format!("{name}({})", args.join(", ")), note);
                    // Its tables come after it, wherever they are in the group.
                    let mut tables: Vec<(&Place, &Class)> = group
                        .items
                        .iter()
                        .filter_map(|item| match item {
                            Item::Class(c) => Some((places.get(c.name.as_str())?, c)),
                            _ => None,
                        })
                        .filter(|(place, _)| {
                            place.function.as_deref().map(method) == Some(name.clone())
                        })
                        .collect();
                    tables.sort_by_key(|(place, c)| {
                        (matches!(c.owner, Owner::Object(_)), place.order)
                    });
                    for (place, class) in tables {
                        lines.table(&place.path, class, &places);
                    }
                }
                Item::Class(class) => match &class.owner {
                    Owner::Table(table) => lines.engine_table(table, class, &constants),
                    _ => {
                        let place = &places[class.name.as_str()];
                        // Unless a function here has it already, or will.
                        if !place.function.as_deref().is_some_and(|f| here.contains(&f)) {
                            lines.table(&place.path, class, &places);
                        }
                    }
                },
                Item::Table { name, note } => {
                    if !note.is_empty() {
                        lines.line(name, note);
                    }
                }
                Item::Constant { name, note } => lines.constant(name, note),
            }
        }
        lines.end_run();
    }
    sheet.join("\n") + "\n"
}

/// `Timer:update` as `timer:update`; any other name as it is.
fn method(name: &str) -> String {
    match name.split_once(':') {
        Some((object, method)) => format!("{}:{method}", snake_case(object)),
        None => name.to_string(),
    }
}

struct Lines<'a> {
    out: &'a mut Vec<String>,
    /// Constants waiting to go on one line.
    run: Vec<String>,
    run_note: String,
    problems: &'a mut Vec<String>,
}

impl Lines<'_> {
    fn line(&mut self, text: &str, note: &str) {
        self.end_run();
        self.push(text, note);
    }

    fn push(&mut self, text: &str, note: &str) {
        let length = note.chars().count();
        if length > NOTE_LIMIT {
            self.problems.push(format!(
                "{text}: the first sentence of its comment has {length} characters, more than {NOTE_LIMIT}: {note}"
            ));
        }
        if note.is_empty() {
            self.out.push(text.to_string());
        } else {
            self.out.push(format!("{text} -- {note}"));
        }
    }

    /// Adds to the line of constants, or starts one if this has a note.
    fn constant(&mut self, name: &str, note: &str) {
        if !note.is_empty() {
            self.end_run();
            self.run_note = note.to_string();
        }
        self.run.push(name.to_string());
    }

    fn end_run(&mut self) {
        let run = std::mem::take(&mut self.run);
        let note = std::mem::take(&mut self.run_note);
        if !run.is_empty() {
            self.push(&ranges(&run).join(", "), &note);
        }
    }

    /// An engine table and its constants. The class's note goes to the
    /// constants that have none of their own, or else to the table.
    fn engine_table(&mut self, table: &str, class: &Class, constants: &BTreeSet<&str>) {
        let fields: Vec<(String, &str)> = class
            .fields
            .iter()
            .map(|f| (join(table, &f.name), f.note.as_str()))
            .filter(|(name, _)| !constants.contains(name.as_str()))
            .collect();
        let mut note = class.note.as_str();
        if !note.is_empty() && fields.iter().all(|(_, note)| !note.is_empty()) {
            self.line(table, note);
            note = "";
        }
        for (name, own) in &fields {
            if own.is_empty() {
                self.constant(name, std::mem::take(&mut note));
            } else {
                self.line(name, own);
            }
        }
    }

    fn table(&mut self, path: &str, class: &Class, places: &BTreeMap<&str, Place>) {
        let fields = &class.fields;
        if !fields.is_empty() && fields.iter().all(|f| f.note.is_empty()) {
            let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
            self.line(&format!("{path} = {{ {} }}", names.join(", ")), &class.note);
            return;
        }
        // A parent's fields go on with the table of its child.
        let inherited = places.iter().any(|(name, place)| {
            *name != class.name
                && place.path == path
                && place.order < places[class.name.as_str()].order
        });
        if !class.note.is_empty() && !(inherited && matches!(class.owner, Owner::Plain)) {
            self.line(path, &class.note);
        }
        for f in fields {
            self.line(&join(path, &f.name), &f.note);
        }
    }
}

/// Puts `KEY_A .. KEY_Z` in place of a long run of letters or numbers.
fn ranges(names: &[String]) -> Vec<String> {
    /// The part before the last letter or number, and what that counts as.
    fn split(name: &str) -> Option<(&str, u32)> {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        if stem.len() < name.len() {
            return Some((stem, name[stem.len()..].parse().ok()?));
        }
        let (at, last) = name.char_indices().last()?;
        Some((&name[..at], last as u32))
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < names.len() {
        let mut end = i + 1;
        while end < names.len()
            && matches!((split(&names[end - 1]), split(&names[end])), (Some((a, m)), Some((b, n))) if a == b && n == m + 1)
        {
            end += 1;
        }
        if end - i >= RANGE {
            out.push(format!("{} .. {}", names[i], names[end - 1]));
        } else {
            out.extend(names[i..end].iter().cloned());
        }
        i = end;
    }
    out
}

/// `document` with `sheet` as the cheatsheet's code block.
fn put_in(document: &str, sheet: &str) -> Result<String, String> {
    let heading = document
        .match_indices("# Cheatsheet\n")
        .map(|(i, _)| i)
        .find(|&i| {
            let line = document[..i].rfind('\n').map_or(0, |n| n + 1);
            document[line..i].chars().all(|c| c == '#')
        })
        .ok_or("no heading \"Cheatsheet\"")?;
    let start = "\n```lua\n";
    let from = heading
        + document[heading..]
            .find(start)
            .ok_or("no code block under \"Cheatsheet\"")?
        + start.len();
    let to = from
        + document[from..]
            .find("```\n")
            .ok_or("the cheatsheet's code block has no end")?;
    Ok(format!("{}{sheet}{}", &document[..from], &document[to..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// The cheatsheet of a meta file with one group, without its title.
    fn sheet(meta: &str) -> String {
        let text = cheatsheet(&format!("-- ## Group\n\n{meta}")).unwrap();
        text.strip_prefix("-- Group\n\n").unwrap().to_string()
    }

    fn file(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
    }

    fn fresh() -> String {
        let meta = fs::read_to_string(file("meta/nekomata.lua")).unwrap();
        cheatsheet(&meta).unwrap_or_else(|e| panic!("meta/nekomata.lua:\n{e}"))
    }

    #[test]
    fn the_cheatsheet_in_the_manual_is_up_to_date() {
        let document = fs::read_to_string(file(CHEATSHEET_FILE)).unwrap();
        let wanted = put_in(&document, &fresh()).unwrap();
        let differs = document
            .lines()
            .zip(wanted.lines())
            .position(|(a, b)| a != b);
        assert!(
            document == wanted,
            "the cheatsheet in {CHEATSHEET_FILE} is out of date (first at line {}); run `just cheatsheet` and commit",
            differs.unwrap_or(document.lines().count().min(wanted.lines().count())) + 1
        );
    }

    /// `just cheatsheet` runs this.
    #[test]
    #[ignore = "writes the cheatsheet; run by `just cheatsheet`"]
    fn write_cheatsheet() {
        let document = fs::read_to_string(file(CHEATSHEET_FILE)).unwrap();
        fs::write(file(CHEATSHEET_FILE), put_in(&document, &fresh()).unwrap()).unwrap();
    }

    #[test]
    fn a_function_has_its_optional_arguments_and_the_first_sentence_of_its_comment() {
        let meta = "---Clears the `screen`, e.g. at\n---the start. More.\n---\n---Even more.\n---@param color integer  a color\n---@param alpha? number  opacity\n---@param ... any\nfunction gfx.clear(color, alpha, ...) end\n";
        assert_eq!(
            sheet(meta),
            "gfx.clear(color, alpha?, ...) -- Clears the screen, e.g. at the start\n"
        );
    }

    #[test]
    fn an_ellipsis_doesnt_end_a_sentence() {
        let meta = "---Calls `f` with `...`. More.\nfunction a() end\n\n---Loops `do ... end` and ... More.\nfunction b() end\n";
        assert_eq!(
            sheet(meta),
            "a() -- Calls f with ...\nb() -- Loops do ... end and ... More\n"
        );
    }

    #[test]
    fn groups_have_their_titles_with_blank_lines_around() {
        let meta = "---@meta\n-- The header.\n\n-- ## One\n\n---A.\nfunction a() end\n\n-- ## Two\n\n---B.\nfunction b() end\n";
        assert_eq!(
            cheatsheet(meta).unwrap(),
            "-- One\n\na() -- A\n\n-- Two\n\nb() -- B\n"
        );
    }

    #[test]
    fn constants_without_a_comment_of_their_own_share_a_line() {
        let meta = "---@class Synth\n---@field VA integer  0\n---@field FM integer  1\n---@field AHD integer  0\nsynth = {}\n\n---A part's model.\nsynth.VA = 0\nsynth.FM = 1\n---The shape.\nsynth.AHD = 0\n";
        assert_eq!(
            sheet(meta),
            "synth.VA, synth.FM -- A part's model\nsynth.AHD -- The shape\n"
        );
    }

    #[test]
    fn long_rows_of_keys_are_ranges() {
        let mut meta =
            "---The keys.\n---@class Input\n---@field BTN1 integer\n---@field BTN2 integer\n"
                .to_string();
        for key in ('A'..='Z')
            .map(String::from)
            .chain((1..=12).map(|n| format!("F{n}")))
        {
            meta += &format!("---@field KEY_{key} integer\n");
        }
        assert_eq!(
            sheet(&(meta + "input = {}\n")),
            "input.BTN1, input.BTN2, input.KEY_A .. input.KEY_Z, input.KEY_F1 .. input.KEY_F12 -- The keys\n"
        );
    }

    #[test]
    fn a_class_declared_again_keeps_its_tables_name() {
        let meta = "---Everything.\n---@class Input\n---@field UP integer  goes up\ninput = {}\n\n---@class Input\n---@field MOUSE integer\n";
        assert_eq!(
            sheet(meta),
            "input -- Everything\ninput.UP -- goes up\ninput.MOUSE\n"
        );
    }

    #[test]
    fn option_tables_come_after_their_function_with_the_way_to_each_field() {
        let meta = "---@class R\n---@field x number\n---@field y number\n\n---@class S\n---@field at? R[]  places\n---@field by table<string, T>  by name\n\n---@class T\n---@field [integer] string  a word\n\n---Does it.\n---@param opts? S\nfunction f(opts) end\n";
        assert_eq!(
            sheet(meta),
            "f(opts?) -- Does it\nopts.at? -- places\nopts.by -- by name\nopts.at[n] = { x, y }\nopts.by.<name>[n] -- a word\n"
        );
    }

    #[test]
    fn an_object_has_its_fields_and_methods() {
        let meta = "---A timer. Keep it.\n---@class N.MyTimer\n---@field left number  seconds left\nlocal MyTimer = {}\n\n---Starts one.\n---@return N.MyTimer\nfunction util.timer() end\n\n---Runs it.\nfunction MyTimer:update(dt) end\n";
        assert_eq!(
            sheet(meta),
            "util.timer() -- Starts one\nmy_timer -- A timer\nmy_timer.left -- seconds left\nmy_timer:update(dt) -- Runs it\n"
        );
    }

    #[test]
    fn what_the_cheatsheet_cant_show_is_a_mistake() {
        let long = format!("---{}\nfunction a() end\n", "x".repeat(101));
        for (meta, why) in [
            ("function a() end\n", "a: needs a comment"),
            (long.as_str(), "has 101 characters"),
            ("---@enum A\n", "can't read `---@enum A`"),
            ("return 1\n", "can't read `return 1`"),
            ("---Lost.\n", "line 3: a comment on nothing"),
        ] {
            let error = cheatsheet(&format!("-- ## Group\n\n{meta}")).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }

    #[test]
    fn only_the_cheatsheets_code_block_is_replaced() {
        for level in ["#", "###"] {
            let before = "```lua\n-- See # Cheatsheet\n```\n\n";
            let document = |code| {
                format!(
                    "{before}{level} Cheatsheet\n\nText.\n\n```lua\n{code}```\n\n```lua\nb()\n```\n"
                )
            };
            assert_eq!(
                put_in(&document("old()\n"), "new()\n").unwrap(),
                document("new()\n")
            );
        }
        assert!(put_in("# Other\n", "").is_err());
    }
}

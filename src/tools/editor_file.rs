//! The **editor file** rules, once for every editor: a folder of editor
//! files and the one open from it. [`EditorFiles`] keeps the file list and
//! which file is picked (rescanning the folder now and then), opens the
//! picked file as a document or read-only ([`ReadOnly`]) when it isn't
//! plain data, runs commands on the document and saves it whole once a
//! gesture ends, notices changes made outside the editor
//! ([`Fingerprint`]), and creates, duplicates, renames and deletes files.
//!
//! Each editor plugs its file kind in through a [`Kind`] adapter and keeps
//! only its own concerns: how it shows the list, its cursor and selection,
//! and its preview. The module never shows a toast: [`EditorFiles::run`]
//! returns an [`Outcome`] and [`EditorFiles::poll`] an [`Event`], and the
//! tab turns them into its own.
//!
//! An outside change that arrives during a gesture waits for the gesture
//! to end; the editor's version is then saved over it, and the outcome
//! says so ([`Outcome::Overwrote`]).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the folder is re-read, so files added or removed outside the
/// tools window show up.
const RESCAN_SECS: f32 = 1.0;

/// A row of a list: raygui's default item height and spacing.
pub(super) const LIST_ROW_H: f32 = 28.0 + 2.0;

/// The first row a list of `len` rows showing `rows` at a time scrolls to
/// for `row` to be in view, moving no further than it must from `scroll`.
pub(super) fn scroll_to(row: usize, scroll: i32, rows: usize, len: usize) -> i32 {
    let (row, rows, len) = (row as i32, rows as i32, len as i32);
    let last = (len - rows).max(0);
    scroll.clamp((row + 1 - rows).max(0), row).min(last)
}

/// An editor file kind: instrument, song or animation. The adapter between
/// [`EditorFiles`] and one kind's document model.
pub(super) trait Kind {
    /// The file's contents, as saved: what is compared with the on-disk
    /// copy to decide whether to write.
    type Data: Clone + PartialEq;
    /// The data being edited, with its undo history.
    type Doc: Clone;
    type Command;
    /// What a rename reports, for the tab's toast.
    type Moved;

    /// Names a file of this kind in messages ("song").
    fn noun(&self) -> &'static str;
    /// The file's text as data, or why it opens read-only.
    fn load(&self, text: &str) -> Result<Self::Data, String>;
    fn save(&self, data: &Self::Data) -> String;
    /// What a new file holds: the text [`EditorFiles::create`] writes.
    fn new_text(&self) -> String;
    /// New files are named `<stem>_<n>`.
    fn stem(&self) -> &str;
    /// A document opened on `data`, with no undo history.
    fn open(&self, data: Self::Data) -> Self::Doc;
    /// A document opened on `data`, the open file read again after an
    /// outside change; `earlier` is the document it replaces. Like
    /// [`Kind::open`] unless the kind keeps unsaved editor state across a
    /// re-read.
    fn reopen(&self, _earlier: &Self::Doc, data: Self::Data) -> Self::Doc {
        self.open(data)
    }
    fn data<'a>(&self, doc: &'a Self::Doc) -> &'a Self::Data;
    /// Applies `command`, or refuses it with the reason, changing nothing.
    fn apply(&self, doc: &mut Self::Doc, command: Self::Command) -> Result<(), String>;
    /// Whether a gesture (a drag, held keys) is open.
    fn in_gesture(&self, doc: &Self::Doc) -> bool;
    /// Moves `dir/<old>.lua` to `dir/<new>.lua`, the name already checked.
    fn move_file(&self, dir: &Path, old: &str, new: &str) -> Result<Self::Moved, String>;
    /// The other files a file's `text` reads when it loads (an
    /// instrument's word files): a change to one re-reads it too.
    fn links(&self, _text: &str) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Why `dir/<name>.lua` can't be deleted (other files link it), or
    /// `Ok` when it can.
    fn check_delete(&self, _dir: &Path, _name: &str) -> Result<(), String> {
        Ok(())
    }
}

/// The two-click delete the editors share: the first press arms it and a
/// second within [`ConfirmDelete::SECS`] confirms. A delete has no undo.
#[derive(Debug, Default)]
pub(super) struct ConfirmDelete {
    /// Seconds left to confirm; 0 when unarmed.
    left: f32,
}

impl ConfirmDelete {
    /// How long a first press waits for the second.
    pub const SECS: f32 = 3.0;

    /// A press: whether it confirms the delete. One that doesn't arms it.
    pub fn press(&mut self) -> bool {
        let confirms = self.is_armed();
        self.left = if confirms { 0.0 } else { Self::SECS };
        confirms
    }

    /// Counts down an unconfirmed press.
    pub fn tick(&mut self, dt: f32) {
        self.left = (self.left - dt).max(0.0);
    }

    pub fn is_armed(&self) -> bool {
        self.left > 0.0
    }

    /// Forgets a press: another file opened, or the delete was refused.
    pub fn disarm(&mut self) {
        self.left = 0.0;
    }
}

/// Renames `dir/<old>.lua` to `dir/<new>.lua`: the move of a kind no other
/// file links.
pub(super) fn plain_move(dir: &Path, old: &str, new: &str) -> Result<(), String> {
    std::fs::rename(
        dir.join(format!("{old}.lua")),
        dir.join(format!("{new}.lua")),
    )
    .map_err(|e| format!("can't rename {old}: {e}"))
}

/// The toast after a [`plain_move`] in the project's `folder`: the game
/// code that loads the file by its old name isn't changed.
pub(super) fn plain_move_toast(folder: &str, old: &str, new: &str) -> String {
    format!(
        "renamed {folder}/{old}.lua to {new}.lua\n\
         fix require(\"{folder}.{old}\") in game code by hand"
    )
}

/// Why a file opens read-only, and its text as it is (empty when it can't
/// be read), for an editor to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadOnly {
    pub reason: String,
    pub text: String,
}

impl ReadOnly {
    /// The toast for an edit the file refuses: `read-only: <reason>`.
    pub fn refusal(&self) -> String {
        format!("read-only: {}", self.reason)
    }
}

/// What a file's metadata looked like when the editor last read or wrote
/// it: its modification time and length, `None` when it's missing. A
/// change to either means someone else wrote it since; the length catches
/// a write in the same timestamp tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fingerprint(Option<(SystemTime, u64)>);

impl Fingerprint {
    pub fn of(path: &Path) -> Self {
        Fingerprint(
            std::fs::metadata(path)
                .and_then(|m| Ok((m.modified()?, m.len())))
                .ok(),
        )
    }

    pub fn is_missing(self) -> bool {
        self.0.is_none()
    }
}

/// The fingerprints of the files a file links ([`Kind::links`]), as last
/// read: a change to any means the file reads differently now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Links(Vec<(PathBuf, Fingerprint)>);

impl Links {
    pub fn of(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Links(
            paths
                .into_iter()
                .map(|p| {
                    let f = Fingerprint::of(&p);
                    (p, f)
                })
                .collect(),
        )
    }

    /// Whether any linked file changed since.
    pub fn changed(&self) -> bool {
        self.0.iter().any(|(p, f)| Fingerprint::of(p) != *f)
    }
}

/// Whether `name` can name an editor file: letters, digits, `_` and `-`,
/// so `require("<folder>.<name>")` links it.
pub(crate) fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(takes_char)
}

/// Whether a name box for an editor file takes typed character `c`.
pub(super) fn takes_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// The lowest-numbered `<stem>_<n>` no name in `existing` takes, ignoring
/// case as macOS and Windows file systems do.
pub(crate) fn next_free_name(stem: &str, existing: &[String]) -> String {
    (1..)
        .map(|n| format!("{stem}_{n}"))
        .find(|name| !existing.iter().any(|e| e.eq_ignore_ascii_case(name)))
        .expect("some number is free")
}

/// The name a copy of `name` gets: `<stem>_copy`, or `<stem>_copy_<n>`
/// with the lowest `n` from 2 that `taken` refuses, where the stem is
/// `name` less a trailing `_copy` or `_copy_<n>`, so a copy of a copy
/// counts up instead of stacking. The instrument editor's Dup and the
/// animation editor's Duplicate animation both name copies this way.
pub(crate) fn copy_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let stem = name
        .strip_suffix("_copy")
        .or_else(|| {
            let (rest, number) = name.rsplit_once('_')?;
            let rest = rest.strip_suffix("_copy")?;
            (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(rest)
        })
        .unwrap_or(name);
    std::iter::once(format!("{stem}_copy"))
        .chain((2..).map(|n| format!("{stem}_copy_{n}")))
        .find(|candidate| !taken(candidate))
        .expect("some number is free")
}

/// What running a command did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Nothing changed, or the change waits for its gesture to end.
    Unchanged,
    Changed,
    /// The command was refused, changing nothing: the reason, as a toast.
    /// A read-only file refuses every command (`read-only: <reason>`).
    Refused(String),
    /// The document is as wanted but the file couldn't be written: why.
    SaveFailed {
        changed: bool,
        error: String,
    },
    /// Saved, over a change made outside the editor during the gesture.
    Overwrote {
        changed: bool,
    },
}

impl Outcome {
    /// Whether the command changed the document.
    pub fn changed(&self) -> bool {
        match self {
            Outcome::Changed => true,
            Outcome::SaveFailed { changed, .. } | Outcome::Overwrote { changed } => *changed,
            Outcome::Unchanged | Outcome::Refused(_) => false,
        }
    }

    /// The toast for it, naming the open file `name`, or `None` when all
    /// went well.
    pub fn message(&self, name: &str) -> Option<String> {
        match self {
            Outcome::Unchanged | Outcome::Changed => None,
            Outcome::Refused(reason) => Some(reason.clone()),
            Outcome::SaveFailed { error, .. } => Some(format!("can't save {name}: {error}")),
            Outcome::Overwrote { .. } => Some(format!(
                "{name} changed outside the editor: saved your edit over it"
            )),
        }
    }
}

/// What [`EditorFiles::poll`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Event {
    Nothing,
    /// The open file changed outside the editor and was read again: a new
    /// document, with no undo history.
    Reread,
    /// Another file opened.
    Opened,
    /// Nothing is picked any more.
    Closed,
}

/// A document and the data as last written to (or read from) its file.
#[derive(Clone)]
struct Editing<K: Kind> {
    doc: K::Doc,
    on_disk: K::Data,
}

struct Open<K: Kind> {
    name: String,
    fingerprint: Fingerprint,
    /// The files it links, as last read or written.
    links: Links,
    state: Result<Editing<K>, ReadOnly>,
}

/// One editor's folder of editor files and the open one.
pub(super) struct EditorFiles<K: Kind> {
    kind: K,
    dir: Option<PathBuf>,
    names: Vec<String>,
    picked: Option<usize>,
    open: Option<Open<K>>,
    rescan_timer: f32,
}

impl<K: Kind> EditorFiles<K> {
    /// The files of `dir` (`None` without a project). The first one opens
    /// at the first [`poll`](Self::poll).
    pub fn new(kind: K, dir: Option<PathBuf>) -> Self {
        let names = dir.as_deref().map(file_names).unwrap_or_default();
        EditorFiles {
            kind,
            dir,
            names,
            picked: None,
            open: None,
            rescan_timer: RESCAN_SECS,
        }
    }

    pub fn kind_mut(&mut self) -> &mut K {
        &mut self.kind
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The file stems in the folder, sorted.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The picked file, an index into [`names`](Self::names).
    pub fn picked(&self) -> Option<usize> {
        self.picked
    }

    pub fn picked_name(&self) -> Option<&str> {
        self.picked
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Picks file `index`, which opens at the next [`poll`](Self::poll).
    /// `None`, or an index past the end, keeps the pick: nothing is picked
    /// only when the folder is empty.
    pub fn pick(&mut self, index: Option<usize>) {
        if let Some(i) = index.filter(|&i| i < self.names.len()) {
            self.picked = Some(i);
        }
    }

    /// Picks the file named `name`, if there is one; returns whether.
    pub fn pick_name(&mut self, name: &str) -> bool {
        let found = self.names.iter().position(|n| n == name);
        if found.is_some() {
            self.picked = found;
        }
        found.is_some()
    }

    /// The scroll that brings the picked file into view in a list `height`
    /// high, from `scroll`.
    pub fn scroll_to_picked(&self, scroll: i32, height: f32) -> i32 {
        let rows = (height / LIST_ROW_H) as usize;
        self.picked
            .map_or(scroll, |row| scroll_to(row, scroll, rows, self.names.len()))
    }

    /// The open file's name.
    pub fn open_name(&self) -> Option<&str> {
        self.open.as_ref().map(|o| o.name.as_str())
    }

    /// Whether a file is open, as a document or read-only.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The open file: its document, or why it's read-only. `None` when
    /// nothing is open.
    pub fn opened(&self) -> Option<Result<&K::Doc, &ReadOnly>> {
        Some(self.open.as_ref()?.state.as_ref().map(|e| &e.doc))
    }

    /// The open document; `None` when nothing is open or it's read-only.
    pub fn doc(&self) -> Option<&K::Doc> {
        Some(&self.open.as_ref()?.state.as_ref().ok()?.doc)
    }

    /// Why the open file is read-only, when it is.
    pub fn read_only(&self) -> Option<&ReadOnly> {
        self.open.as_ref()?.state.as_ref().err()
    }

    /// Whether the open document holds a change its file doesn't: a
    /// gesture still open, or a failed write.
    pub fn is_unsaved(&self) -> bool {
        self.editing()
            .is_some_and(|e| *self.kind.data(&e.doc) != e.on_disk)
    }

    fn editing(&self) -> Option<&Editing<K>> {
        self.open.as_ref()?.state.as_ref().ok()
    }

    /// The kind's noun after "a" or "an": "a song", "an animation file".
    fn a_noun(&self) -> String {
        let noun = self.kind.noun();
        let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        format!("{article} {noun}")
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(format!("{name}.lua")))
    }

    fn in_gesture(&self) -> bool {
        self.editing().is_some_and(|e| self.kind.in_gesture(&e.doc))
    }

    /// Runs `command` on the open document, then writes the file once no
    /// gesture is open and the document differs from it.
    pub fn run(&mut self, command: K::Command) -> Outcome {
        let path = match self.open_name().and_then(|n| self.path(n)) {
            Some(path) => path,
            None => return Outcome::Unchanged,
        };
        let Some(open) = self.open.as_mut() else {
            return Outcome::Unchanged;
        };
        let editing = match &mut open.state {
            Ok(editing) => editing,
            Err(read_only) => return Outcome::Refused(read_only.refusal()),
        };
        let before = self.kind.data(&editing.doc).clone();
        if let Err(reason) = self.kind.apply(&mut editing.doc, command) {
            return Outcome::Refused(reason);
        }
        let data = self.kind.data(&editing.doc);
        let changed = *data != before;
        if self.kind.in_gesture(&editing.doc) || *data == editing.on_disk {
            return if changed {
                Outcome::Changed
            } else {
                Outcome::Unchanged
            };
        }
        let outside = Fingerprint::of(&path) != open.fingerprint;
        let text = self.kind.save(data);
        match std::fs::write(&path, &text) {
            Ok(()) => {
                editing.on_disk = data.clone();
                open.fingerprint = Fingerprint::of(&path);
                open.links = Links::of(self.kind.links(&text));
                if outside {
                    Outcome::Overwrote { changed }
                } else if changed {
                    Outcome::Changed
                } else {
                    Outcome::Unchanged
                }
            }
            Err(e) => Outcome::SaveFailed {
                changed,
                error: e.to_string(),
            },
        }
    }

    /// Advances the rescan clock by `dt` seconds, then opens the picked
    /// file if another one is open, re-reads it if it changed outside the
    /// editor, or closes it if nothing is picked. Waits while a gesture is
    /// open.
    pub fn poll(&mut self, dt: f32) -> Event {
        if self.in_gesture() {
            return Event::Nothing;
        }
        self.rescan_timer -= dt;
        if self.rescan_timer <= 0.0 {
            self.rescan();
        }
        if self.picked.is_none() && !self.names.is_empty() {
            self.picked = Some(0);
        }
        let Some(name) = self.picked_name().map(str::to_string) else {
            return match self.open.take() {
                Some(_) => Event::Closed,
                None => Event::Nothing,
            };
        };
        let Some(path) = self.path(&name) else {
            return Event::Nothing;
        };
        let fingerprint = Fingerprint::of(&path);
        if fingerprint.is_missing() {
            // Deleted or moved away: the list catches up at once.
            self.rescan();
            return match self.picked_name().map(str::to_string) {
                Some(next) if next != name => self.open_file(&next),
                Some(_) => Event::Nothing,
                None => match self.open.take() {
                    Some(_) => Event::Closed,
                    None => Event::Nothing,
                },
            };
        }
        match &self.open {
            Some(open)
                if open.name == name
                    && open.fingerprint == fingerprint
                    && !open.links.changed() =>
            {
                Event::Nothing
            }
            Some(open) if open.name == name => {
                self.open_file(&name);
                Event::Reread
            }
            _ => self.open_file(&name),
        }
    }

    /// Reads file `name` and opens it.
    fn open_file(&mut self, name: &str) -> Event {
        let Some(path) = self.path(name) else {
            return Event::Nothing;
        };
        let fingerprint = Fingerprint::of(&path);
        let mut links = Links::default();
        // The file read again: the document it replaces.
        let earlier = self
            .open
            .as_ref()
            .filter(|open| open.name == name)
            .and_then(|open| open.state.as_ref().ok())
            .map(|editing| &editing.doc);
        let state = match std::fs::read_to_string(&path) {
            Ok(text) => {
                links = Links::of(self.kind.links(&text));
                match self.kind.load(&text) {
                    Ok(data) => Ok(Editing {
                        doc: match earlier {
                            Some(earlier) => self.kind.reopen(earlier, data.clone()),
                            None => self.kind.open(data.clone()),
                        },
                        on_disk: data,
                    }),
                    Err(reason) => Err(ReadOnly { reason, text }),
                }
            }
            Err(e) => Err(ReadOnly {
                reason: format!("can't read it: {e}"),
                text: String::new(),
            }),
        };
        self.open = Some(Open {
            name: name.to_string(),
            fingerprint,
            links,
            state,
        });
        Event::Opened
    }

    /// Re-reads the folder's file list now. When the picked file is gone,
    /// the file now at its position is picked (the last one past the end);
    /// nothing is picked only when the folder is empty.
    pub fn rescan(&mut self) {
        self.rescan_timer = RESCAN_SECS;
        let Some(dir) = &self.dir else { return };
        let picked = self.picked_name().map(str::to_string);
        let at = self.picked;
        self.names = file_names(dir);
        self.picked = match (picked, at) {
            (Some(name), Some(at)) => self
                .names
                .iter()
                .position(|n| *n == name)
                .or_else(|| self.names.len().checked_sub(1).map(|last| at.min(last))),
            _ => None,
        };
    }

    /// The folder new files are saved in, or why there is none: no
    /// project.
    pub fn save_dir(&self) -> Result<PathBuf, String> {
        self.dir
            .clone()
            .ok_or_else(|| format!("no project: nowhere to save {}", self.a_noun()))
    }

    /// Saves a new file under the next free `<stem>_<n>` name and picks
    /// it. Returns its name.
    pub fn create(&mut self) -> Result<String, String> {
        let dir = self.save_dir()?;
        self.rescan();
        let name = next_free_name(self.kind.stem(), &self.names);
        let text = self.kind.new_text();
        self.save_new(&dir, &name, &text)?;
        Ok(name)
    }

    /// Saves `data` as a new file named for a copy of `from`
    /// ([`copy_name`]: `kick_copy`, then `kick_copy_2`; a name another
    /// file has in any letter case counts as taken, as for a rename) and
    /// picks it: a duplicate, which shares nothing with the file it was
    /// copied from. Never overwrites a file. Returns its name.
    pub fn duplicate(&mut self, from: &str, data: &K::Data) -> Result<String, String> {
        let dir = self.save_dir()?;
        self.rescan();
        let names = &self.names;
        let name = copy_name(from, |candidate| {
            names.iter().any(|n| n.eq_ignore_ascii_case(candidate))
        });
        let text = self.kind.save(data);
        self.save_new(&dir, &name, &text)?;
        Ok(name)
    }

    /// Writes `text` to a new file `name` in `dir` (create-new: never
    /// over one), rescans and picks it.
    fn save_new(&mut self, dir: &Path, name: &str, text: &str) -> Result<(), String> {
        let path = dir.join(format!("{name}.lua"));
        std::fs::create_dir_all(dir)
            .and_then(|()| {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?
                    .write_all(text.as_bytes())
            })
            .map_err(|e| format!("can't save {name}: {e}"))?;
        self.rescan();
        self.pick_name(name);
        Ok(())
    }

    /// Renames the open file to `new`, keeping it open with its document
    /// and undo history. Refuses a name that isn't a file name or that
    /// another file has in any letter case; changing only the case of the
    /// file's own name is fine.
    pub fn rename(&mut self, new: &str) -> Result<K::Moved, String> {
        let (Some(dir), Some(old)) = (self.dir.clone(), self.open_name().map(str::to_string))
        else {
            return Err(format!("open {} first", self.a_noun()));
        };
        let (noun, a_noun) = (self.kind.noun(), self.a_noun());
        if !is_file_name(new) {
            return Err(format!(
                "\"{new}\" isn't {a_noun} name: use letters, digits, _ and -"
            ));
        }
        if new == old {
            return Err(format!("the {noun} is already named {old}"));
        }
        self.rescan();
        if self
            .names
            .iter()
            .any(|n| *n != old && n.eq_ignore_ascii_case(new))
        {
            return Err(format!("{a_noun} named {new} already exists"));
        }
        let moved = self.kind.move_file(&dir, &old, new)?;
        let fingerprint = Fingerprint::of(&dir.join(format!("{new}.lua")));
        if let Some(open) = self.open.as_mut() {
            open.name = new.to_string();
            open.fingerprint = fingerprint;
        }
        self.rescan();
        self.pick_name(new);
        Ok(moved)
    }

    /// The open file's name, or why it can't be deleted: nothing is open,
    /// or its kind refuses ([`Kind::check_delete`]).
    pub fn deletable(&self) -> Result<String, String> {
        let Some(name) = self.open_name().map(str::to_string) else {
            return Err(format!("open {} first", self.a_noun()));
        };
        let dir = self.dir().expect("an open file has a folder");
        self.kind.check_delete(dir, &name)?;
        Ok(name)
    }

    /// Deletes the open file, unless [`deletable`](Self::deletable)
    /// refuses. The file now at its position is picked, or nothing when
    /// the folder is left empty. Returns its name.
    pub fn delete(&mut self) -> Result<String, String> {
        let name = self.deletable()?;
        let path = self.path(&name).expect("an open file has a folder");
        std::fs::remove_file(&path).map_err(|e| format!("can't delete {name}: {e}"))?;
        self.pick_name(&name);
        self.rescan();
        Ok(name)
    }
}

/// The file stems of every `*.lua` file in `dir`, sorted. A missing folder
/// has none.
fn file_names(dir: &Path) -> Vec<String> {
    super::instrument_rename::lua_files(dir)
        .into_iter()
        .map(|(stem, _)| stem)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::song_doc::{self, Command, SongKind};
    use std::time::{Duration, SystemTime};

    /// A folder of song files, opened with `song` picked.
    fn songs(files: &[(&str, &str)]) -> (tempfile::TempDir, EditorFiles<SongKind>) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(format!("{name}.lua")), text).unwrap();
        }
        let mut files = EditorFiles::new(SongKind, Some(dir.path().to_path_buf()));
        if files.pick_name("song") {
            assert_eq!(files.poll(0.0), Event::Opened);
        }
        (dir, files)
    }

    fn empty() -> String {
        song_doc::save(&song_doc::new_song())
    }

    /// The song file text at `bpm`.
    fn at_bpm(bpm: f32) -> String {
        song_doc::save(&song_doc::Song {
            bpm,
            ..song_doc::new_song()
        })
    }

    fn read(dir: &tempfile::TempDir, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.path().join(format!("{name}.lua"))).ok()
    }

    fn bpm(files: &EditorFiles<SongKind>) -> f32 {
        files.doc().unwrap().song().bpm
    }

    /// Sets the file's modification time, as a write in another tick would.
    fn touch(dir: &tempfile::TempDir, name: &str, secs: u64) {
        crate::vfs::touch(
            &dir.path().join(format!("{name}.lua")),
            SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
        );
    }

    fn mtime(dir: &tempfile::TempDir, name: &str) -> SystemTime {
        std::fs::metadata(dir.path().join(format!("{name}.lua")))
            .unwrap()
            .modified()
            .unwrap()
    }

    #[test]
    fn a_picked_file_below_the_list_scrolls_into_view() {
        let names: Vec<String> = (0..20).map(|n| format!("s{n:02}")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), "return {}")).collect();
        let (_dir, mut files) = songs(&files);
        let five_rows = 5.5 * LIST_ROW_H;
        assert_eq!(files.scroll_to_picked(0, five_rows), 0, "nothing picked");
        files.pick_name("s04");
        assert_eq!(files.scroll_to_picked(0, five_rows), 0);
        files.pick_name("s12");
        assert_eq!(files.scroll_to_picked(0, five_rows), 8);
    }

    #[test]
    fn a_gesture_is_saved_once_when_it_ends() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        assert_eq!(files.run(Command::Begin), Outcome::Unchanged);
        assert_eq!(files.run(Command::SetBpm(100.0)), Outcome::Changed);
        assert_eq!(files.run(Command::SetBpm(90.0)), Outcome::Changed);
        assert_eq!(read(&dir, "song"), Some(empty()), "nothing half-finished");
        assert!(files.is_unsaved());
        assert_eq!(files.run(Command::End), Outcome::Unchanged);
        assert_eq!(read(&dir, "song"), Some(at_bpm(90.0)));
        assert!(!files.is_unsaved());
    }

    #[test]
    fn an_unchanged_document_is_never_written() {
        let (dir, mut files) = songs(&[("song", &at_bpm(90.0))]);
        touch(&dir, "song", 1_000);
        assert_eq!(files.poll(0.0), Event::Reread);
        assert_eq!(files.run(Command::SetBpm(90.0)), Outcome::Unchanged);
        assert_eq!(files.run(Command::Begin), Outcome::Unchanged);
        assert_eq!(files.run(Command::SetBpm(80.0)), Outcome::Changed);
        assert_eq!(files.run(Command::SetBpm(90.0)), Outcome::Changed);
        assert_eq!(files.run(Command::End), Outcome::Unchanged);
        assert_eq!(
            mtime(&dir, "song"),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000)
        );
    }

    #[test]
    fn a_read_only_file_refuses_every_command_and_is_never_written() {
        let text = "return { bpm = 2 * 60 }";
        let (dir, mut files) = songs(&[("song", text)]);
        let read_only = files.read_only().unwrap().clone();
        assert_eq!(read_only.text, text, "kept for the editor to show");
        assert_eq!(
            files.run(Command::SetBpm(90.0)),
            Outcome::Refused(format!("read-only: {}", read_only.reason))
        );
        assert_eq!(read(&dir, "song").as_deref(), Some(text));
        assert!(files.doc().is_none());
    }

    #[test]
    fn a_write_that_fails_says_why_and_the_document_stays_unsaved() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        let path = dir.path().join("song.lua");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let outcome = files.run(Command::SetBpm(90.0));
        assert!(
            matches!(outcome, Outcome::SaveFailed { changed: true, .. }),
            "{outcome:?}"
        );
        assert!(
            outcome
                .message("song")
                .unwrap()
                .starts_with("can't save song: ")
        );
        assert_eq!(bpm(&files), 90.0);
        assert!(files.is_unsaved());
    }

    #[test]
    fn an_outside_change_is_read_again_with_a_fresh_undo_history() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        files.run(Command::SetBpm(90.0));
        std::fs::write(dir.path().join("song.lua"), at_bpm(75.0)).unwrap();
        // Same length as the editor's own save, so only the clock tells the
        // two apart; it may not have ticked since.
        touch(&dir, "song", 1);
        assert_eq!(files.poll(0.0), Event::Reread);
        assert_eq!(bpm(&files), 75.0);
        assert_eq!(files.run(Command::Undo), Outcome::Unchanged);
        assert_eq!(bpm(&files), 75.0, "undo never brings back what's gone");
        assert_eq!(files.poll(0.0), Event::Nothing);
    }

    #[test]
    fn a_write_in_the_same_tick_with_another_length_is_noticed() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        let before = mtime(&dir, "song");
        std::fs::write(dir.path().join("song.lua"), at_bpm(75.5)).unwrap();
        crate::vfs::touch(&dir.path().join("song.lua"), before);
        assert_eq!(files.poll(0.0), Event::Reread);
        assert_eq!(bpm(&files), 75.5);
    }

    #[test]
    fn an_outside_change_during_a_gesture_waits_and_is_saved_over() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        files.run(Command::Begin);
        files.run(Command::SetBpm(90.0));
        std::fs::write(dir.path().join("song.lua"), at_bpm(75.0)).unwrap();
        touch(&dir, "song", 1);
        assert_eq!(files.poll(1.0), Event::Nothing, "the drag goes on");
        assert_eq!(bpm(&files), 90.0);
        let outcome = files.run(Command::End);
        assert_eq!(outcome, Outcome::Overwrote { changed: false });
        assert!(
            outcome
                .message("song")
                .unwrap()
                .contains("outside the editor")
        );
        assert_eq!(read(&dir, "song"), Some(at_bpm(90.0)));
        assert_eq!(files.poll(0.0), Event::Nothing, "its own write");
    }

    #[test]
    fn a_vanished_file_gives_way_to_the_one_at_its_position() {
        let (dir, mut files) = songs(&[("a", &empty()), ("song", &empty()), ("c", &empty())]);
        std::fs::remove_file(dir.path().join("song.lua")).unwrap();
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.open_name(), Some("c"));
        std::fs::remove_file(dir.path().join("c.lua")).unwrap();
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.open_name(), Some("a"), "the last one, past the end");
        std::fs::remove_file(dir.path().join("a.lua")).unwrap();
        assert_eq!(files.poll(0.0), Event::Closed);
        assert_eq!((files.picked(), files.is_open()), (None, false));
    }

    #[test]
    fn nothing_is_picked_only_when_the_folder_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = EditorFiles::new(SongKind, Some(dir.path().to_path_buf()));
        assert_eq!(files.poll(0.0), Event::Nothing);
        assert_eq!(files.picked(), None);
        std::fs::write(dir.path().join("verse.lua"), empty()).unwrap();
        std::fs::write(dir.path().join("intro.lua"), empty()).unwrap();
        files.rescan();
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.open_name(), Some("intro"), "the first one");
        files.pick(None);
        files.pick(Some(7));
        assert_eq!(files.poll(0.0), Event::Nothing, "a deselect keeps it open");
        assert_eq!(files.open_name(), Some("intro"));
    }

    #[test]
    fn a_file_added_outside_shows_up_at_the_next_rescan() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        std::fs::write(dir.path().join("verse.lua"), empty()).unwrap();
        files.poll(0.5);
        assert_eq!(files.names(), ["song"]);
        files.poll(0.5);
        assert_eq!(files.names(), ["song", "verse"]);
        assert_eq!(files.picked_name(), Some("song"));
    }

    #[test]
    fn deleting_the_open_file_picks_the_one_at_its_position() {
        let (dir, mut files) = songs(&[("a", &empty()), ("song", &empty()), ("z", &empty())]);
        assert_eq!(files.delete().as_deref(), Ok("song"));
        assert_eq!(read(&dir, "song"), None);
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.open_name(), Some("z"));
        files.delete().unwrap();
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.open_name(), Some("a"));
        files.delete().unwrap();
        assert_eq!(files.poll(0.0), Event::Closed);
        assert!(files.names().is_empty());
    }

    #[test]
    fn a_new_file_takes_the_next_free_name_in_any_case() {
        let (dir, mut files) = songs(&[("Song_1", &empty()), ("song_3", &empty())]);
        assert_eq!(files.create().as_deref(), Ok("song_2"));
        assert_eq!(read(&dir, "song_2"), Some(empty()));
        assert_eq!(files.picked_name(), Some("song_2"));
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.create().as_deref(), Ok("song_4"));
    }

    #[test]
    fn a_duplicate_takes_a_name_no_file_has_in_any_case_and_picks_it() {
        let (dir, mut files) = songs(&[("song", &at_bpm(90.0)), ("Song_Copy", &empty())]);
        let data = song_doc::load(&at_bpm(90.0)).unwrap();
        assert_eq!(files.duplicate("song", &data).as_deref(), Ok("song_copy_2"));
        assert_eq!(read(&dir, "song_copy_2"), Some(at_bpm(90.0)));
        assert_eq!(read(&dir, "Song_Copy"), Some(empty()), "not overwritten");
        assert_eq!(files.picked_name(), Some("song_copy_2"));
    }

    #[test]
    fn a_rename_keeps_the_document_and_its_undo() {
        let (dir, mut files) = songs(&[("song", &empty())]);
        files.run(Command::SetBpm(90.0));
        assert_eq!(files.rename("verse"), Ok(()));
        assert_eq!(read(&dir, "song"), None);
        assert_eq!(files.picked_name(), Some("verse"));
        assert_eq!(files.poll(0.0), Event::Nothing, "never an outside change");
        files.run(Command::Undo);
        assert_eq!(read(&dir, "verse"), Some(empty()));
    }

    #[test]
    fn a_rename_refuses_a_bad_name_or_one_taken_in_any_case() {
        let (dir, mut files) = songs(&[("song", &empty()), ("intro", &empty())]);
        assert_eq!(
            files.rename("Intro"),
            Err("a song named Intro already exists".into())
        );
        assert_eq!(
            files.rename("my song"),
            Err("\"my song\" isn't a song name: use letters, digits, _ and -".into())
        );
        assert_eq!(read(&dir, "song"), Some(empty()));
        assert_eq!(files.rename("Song"), Ok(()), "only the case changes");
        assert_eq!(files.open_name(), Some("Song"));
    }

    #[test]
    fn only_lua_files_are_listed_by_name_and_a_missing_folder_lists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("nested.lua")).unwrap();
        for file in ["jump.lua", "coin.lua", "notes.txt"] {
            std::fs::write(dir.path().join(file), "return {}").unwrap();
        }
        let files = EditorFiles::new(SongKind, Some(dir.path().to_path_buf()));
        assert_eq!(files.names(), ["coin", "jump"]);
        let missing = EditorFiles::new(SongKind, Some(dir.path().join("gone")));
        assert!(missing.names().is_empty());
    }

    use crate::tools::factory_presets;
    use crate::tools::instrument_doc::{self, InstrumentKind};

    /// A project with `instruments/bass.lua` open and `songs/verse.lua`
    /// linking it.
    fn bass_project() -> (tempfile::TempDir, EditorFiles<InstrumentKind>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("instruments")).unwrap();
        std::fs::create_dir_all(dir.path().join("songs")).unwrap();
        std::fs::write(
            dir.path().join("instruments/bass.lua"),
            "return { volume = 0.5 }",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("songs/verse.lua"),
            "return { instruments = { b = require(\"instruments.bass\") } }\n",
        )
        .unwrap();
        let kind = InstrumentKind {
            factory_preset: factory_presets::library()[0],
            project: Some(dir.path().to_path_buf()),
        };
        let mut files = EditorFiles::new(kind, Some(dir.path().join("instruments")));
        files.pick_name("bass");
        assert_eq!(files.poll(0.0), Event::Opened);
        (dir, files)
    }

    fn project_file(dir: &tempfile::TempDir, rel: &str) -> Option<String> {
        std::fs::read_to_string(dir.path().join(rel)).ok()
    }

    #[test]
    fn an_instrument_rename_rewrites_the_linking_songs_and_keeps_undo() {
        let (dir, mut files) = bass_project();
        files.run(instrument_doc::Command::Set(
            instrument_doc::Field::Volume,
            0.25,
        ));
        let renamed = files.rename("sub").unwrap();
        assert_eq!(renamed.songs, ["verse"]);
        assert_eq!(project_file(&dir, "instruments/bass.lua"), None);
        assert!(
            project_file(&dir, "songs/verse.lua")
                .unwrap()
                .contains("require(\"instruments.sub\")")
        );
        assert_eq!(files.poll(0.0), Event::Nothing);
        files.run(instrument_doc::Command::Undo);
        let undone =
            instrument_doc::load(&project_file(&dir, "instruments/sub.lua").unwrap()).unwrap();
        assert_eq!(undone.volume, 0.5, "undo reaches the renamed file");
    }

    #[test]
    fn an_instrument_rename_stops_before_anything_moves_when_a_song_cant_be_read() {
        let (dir, mut files) = bass_project();
        std::fs::write(dir.path().join("songs/broken.lua"), [0xff, 0xfe]).unwrap();
        let refused = files.rename("sub").unwrap_err();
        assert!(refused.starts_with("can't read song broken"), "{refused}");
        assert!(project_file(&dir, "instruments/bass.lua").is_some());
        assert!(
            project_file(&dir, "songs/verse.lua")
                .unwrap()
                .contains("instruments.bass")
        );
        assert_eq!(files.open_name(), Some("bass"));
    }

    #[test]
    fn an_instrument_a_song_links_isnt_deleted_and_the_refusal_names_it() {
        let (dir, mut files) = bass_project();
        std::fs::write(
            dir.path().join("songs/intro.lua"),
            "return { instruments = { b = require 'instruments.bass' } }\n",
        )
        .unwrap();
        let refused = files.delete().unwrap_err();
        assert_eq!(
            refused,
            "can't delete instruments/bass.lua: linked by songs intro, verse"
        );
        assert_eq!(files.deletable(), Err(refused));
        assert!(project_file(&dir, "instruments/bass.lua").is_some());
        assert_eq!(files.open_name(), Some("bass"));
    }

    #[test]
    fn an_instrument_only_similar_names_link_is_deleted() {
        let (dir, mut files) = bass_project();
        std::fs::write(
            dir.path().join("songs/verse.lua"),
            "return { instruments = { a = require(\"instruments.bass2\"), \
             b = require(\"instruments.bassline\") } }\n",
        )
        .unwrap();
        assert_eq!(files.delete().as_deref(), Ok("bass"));
        assert_eq!(project_file(&dir, "instruments/bass.lua"), None);
    }

    #[test]
    fn an_instrument_delete_stops_when_a_song_cant_be_read() {
        let (dir, mut files) = bass_project();
        std::fs::write(dir.path().join("songs/verse.lua"), "return {}").unwrap();
        std::fs::write(dir.path().join("songs/broken.lua"), [0xff, 0xfe]).unwrap();
        let refused = files.delete().unwrap_err();
        assert!(
            refused.starts_with("can't delete instruments/bass.lua: can't read song broken"),
            "{refused}"
        );
        assert!(project_file(&dir, "instruments/bass.lua").is_some());
    }

    #[test]
    fn a_delete_takes_a_second_press_that_lapses() {
        let mut confirm = ConfirmDelete::default();
        assert!(!confirm.press(), "the first press only arms");
        assert!(confirm.is_armed());
        assert!(confirm.press(), "the second confirms");
        assert!(!confirm.is_armed());

        confirm.press();
        confirm.tick(ConfirmDelete::SECS + 0.1);
        assert!(!confirm.press(), "lapsed: asked again");

        confirm.disarm();
        assert!(!confirm.press(), "disarmed: asked again");
    }

    #[test]
    fn a_new_instrument_copies_the_picked_factory_preset_under_a_numbered_name() {
        let (dir, mut files) = bass_project();
        let coin = *factory_presets::library()
            .iter()
            .find(|p| p.name == "fx_coin")
            .unwrap();
        files.kind_mut().factory_preset = coin;
        assert_eq!(files.create().unwrap(), "fx_coin_1");
        assert_eq!(
            project_file(&dir, "instruments/fx_coin_1.lua").unwrap(),
            coin.text,
            "a copy of the preset's file, as it is"
        );
        assert_eq!(files.create().unwrap(), "fx_coin_2");
        assert_eq!(
            project_file(&dir, "instruments/fx_coin_2.lua").unwrap(),
            coin.text
        );
    }

    /// A `taken` test for [`copy_name`]: the names in `names`, exactly.
    fn taken(names: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |n| names.contains(&n)
    }

    #[test]
    fn a_copy_is_named_copy_then_counts_up_from_2() {
        assert_eq!(copy_name("kick", taken(&[])), "kick_copy");
        assert_eq!(copy_name("kick", taken(&["kick_copy"])), "kick_copy_2");
        assert_eq!(
            copy_name("kick", taken(&["kick_copy", "kick_copy_2"])),
            "kick_copy_3"
        );
        // The lowest free number, not one past the highest.
        assert_eq!(
            copy_name("kick", taken(&["kick_copy", "kick_copy_3"])),
            "kick_copy_2"
        );
    }

    #[test]
    fn a_copy_of_a_copy_counts_up_instead_of_stacking() {
        assert_eq!(copy_name("kick_copy", taken(&["kick_copy"])), "kick_copy_2");
        assert_eq!(
            copy_name("kick_copy_2", taken(&["kick_copy", "kick_copy_2"])),
            "kick_copy_3"
        );
        // Removed only when trailing, and only `_copy` or `_copy_<digits>`.
        assert_eq!(copy_name("copy_kick", taken(&[])), "copy_kick_copy");
        assert_eq!(copy_name("kick_copyx", taken(&[])), "kick_copyx_copy");
        assert_eq!(copy_name("kick_copy_a", taken(&[])), "kick_copy_a_copy");
        assert_eq!(copy_name("kick_2", taken(&[])), "kick_2_copy");
    }

    #[test]
    fn a_copy_name_is_free_under_the_callers_taken_test() {
        let names = ["Kick_Copy".to_string()];
        let any_case = |n: &str| names.iter().any(|e| e.eq_ignore_ascii_case(n));
        assert_eq!(copy_name("kick", any_case), "kick_copy_2");
        let exact = |n: &str| names.iter().any(|e| e == n);
        assert_eq!(copy_name("kick", exact), "kick_copy");
    }

    use crate::tools::anim_doc::{self, AnimationKind};

    #[test]
    fn a_command_the_kind_refuses_changes_nothing_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = EditorFiles::new(AnimationKind, Some(dir.path().to_path_buf()));
        assert_eq!(
            files.delete(),
            Err("open an animation file first".into()),
            "a noun's article fits it"
        );
        assert_eq!(files.create().as_deref(), Ok("anim_1"));
        assert_eq!(files.poll(0.0), Event::Opened);
        let text = read(&dir, "anim_1").unwrap();
        assert_eq!(text, anim_doc::save(&anim_doc::new_file()));
        assert_eq!(
            files.run(anim_doc::Command::DeleteAnimation { animation: 0 }),
            Outcome::Refused("a file keeps at least one animation".into())
        );
        assert_eq!(read(&dir, "anim_1"), Some(text));
        assert!(!files.is_unsaved());
    }
}

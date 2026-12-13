//! Patches tab: lists the project's patch files (`patches/*.lua`), loads
//! the selected one into a [`PatchDoc`] and plays it through the callback
//! mixer on Space. A file that isn't plain patch data opens read-only with
//! its reason shown. F2 renames the selected patch file and rewrites the
//! pattern files that link it ([`patch_rename`]).

use super::audition;
use super::patch_doc::{self, PatchDoc, ReadOnly};
use super::patch_rename;
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::modulator::ModShape;
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the file list is re-read, so patches added or removed outside
/// the tools window show up.
const RESCAN_SECS: f32 = 1.0;

/// The selected patch file as last read from disk.
struct Opened {
    name: String,
    mtime: Option<SystemTime>,
    doc: Result<PatchDoc, ReadOnly>,
}

pub(super) struct State {
    dir: Option<PathBuf>,
    names: Vec<String>,
    scroll: i32,
    active: i32,
    focus: i32,
    opened: Option<Opened>,
    /// The voice Space started, released when Space comes up (ADSR).
    held_voice: Option<u32>,
    can_play: bool,
    rescan_timer: f32,
    /// The new name being typed after F2, while a rename is in progress.
    renaming: Option<String>,
}

impl State {
    /// `project_dir` is the project root; patch files live in its
    /// `patches/` folder. `can_play` is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let dir = project_dir.map(|d| d.join("patches"));
        let names = dir.as_deref().map(patch_names).unwrap_or_default();
        Self {
            dir,
            names,
            scroll: 0,
            active: -1,
            focus: -1,
            opened: None,
            held_voice: None,
            can_play,
            rescan_timer: RESCAN_SECS,
            renaming: None,
        }
    }

    /// True while a rename is being typed: the tools window then leaves
    /// letter and number keys (and Escape) to this tab.
    pub(super) fn is_typing(&self) -> bool {
        self.renaming.is_some()
    }

    fn selected_name(&self) -> Option<&str> {
        usize::try_from(self.active)
            .ok()
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Opens the selected file when the selection changed, or re-reads it
    /// when it changed on disk.
    fn sync_selection(&mut self) {
        let (Some(dir), Some(name)) = (self.dir.clone(), self.selected_name()) else {
            self.opened = None;
            return;
        };
        let path = dir.join(format!("{name}.lua"));
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some(o) = &self.opened
            && o.name == name
            && o.mtime == mtime
        {
            return;
        }
        let doc = std::fs::read_to_string(&path)
            .map_err(|e| ReadOnly(format!("can't read it: {e}")))
            .and_then(|text| patch_doc::load(&text));
        self.opened = Some(Opened {
            name: name.to_string(),
            mtime,
            doc,
        });
    }

    fn rescan(&mut self) {
        let Some(dir) = &self.dir else { return };
        let selected = self.selected_name().map(str::to_string);
        self.names = patch_names(dir);
        self.active = selected
            .and_then(|s| self.names.iter().position(|n| *n == s))
            .map_or(-1, |i| i as i32);
    }
}

/// The patch names (file stems) of every `*.lua` file in `dir`, sorted.
/// A missing folder has none.
fn patch_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "lua"))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .collect();
    names.sort();
    names
}

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State, dt: f32) -> Option<String> {
    if state.renaming.is_some() {
        return type_rename(rl, state);
    }
    state.rescan_timer -= dt;
    if state.rescan_timer <= 0.0 {
        state.rescan_timer = RESCAN_SECS;
        state.rescan();
    }

    let n = state.names.len() as i32;
    if n > 0 {
        if rl.is_key_pressed(KeyboardKey::KEY_UP) || rl.is_key_pressed(KeyboardKey::KEY_W) {
            state.active = if state.active <= 0 {
                n - 1
            } else {
                state.active - 1
            };
        }
        if rl.is_key_pressed(KeyboardKey::KEY_DOWN) || rl.is_key_pressed(KeyboardKey::KEY_S) {
            state.active = if state.active < 0 || state.active >= n - 1 {
                0
            } else {
                state.active + 1
            };
        }
    }
    state.sync_selection();

    if rl.is_key_released(KeyboardKey::KEY_SPACE)
        && let Some(id) = state.held_voice.take()
    {
        audition::note_off(id);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        return play(state);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_F2) {
        return match state.selected_name() {
            Some(name) => {
                state.renaming = Some(name.to_string());
                None
            }
            None => Some("select a patch first".into()),
        };
    }
    None
}

/// Edits the new name: Enter renames, Escape cancels.
fn type_rename(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let typed = state.renaming.as_mut()?;
    while let Some(c) = rl.get_char_pressed() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            typed.push(c);
        }
    }
    if rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE)
        || rl.is_key_pressed_repeat(KeyboardKey::KEY_BACKSPACE)
    {
        typed.pop();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.renaming = None;
        return None;
    }
    if !rl.is_key_pressed(KeyboardKey::KEY_ENTER) && !rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER) {
        return None;
    }
    let new = typed.clone();
    let (Some(old), Some(project)) = (
        state.selected_name().map(str::to_string),
        state.dir.as_deref().and_then(Path::parent),
    ) else {
        state.renaming = None;
        return None;
    };
    if new == old {
        state.renaming = None;
        return None;
    }
    match patch_rename::rename(project, &old, &new) {
        Ok(renamed) => {
            state.renaming = None;
            state.rescan();
            state.active = state
                .names
                .iter()
                .position(|n| *n == new)
                .map_or(-1, |i| i as i32);
            state.sync_selection();
            Some(renamed.toast(&old, &new))
        }
        // Stay in the rename so the name can be fixed.
        Err(reason) => Some(reason),
    }
}

/// Plays the opened patch; a sustained (ADSR) voice is held until Space
/// comes up. Returns a toast when there is nothing to play.
fn play(state: &mut State) -> Option<String> {
    if !state.can_play {
        return Some("no audio device".into());
    }
    let doc = match state.opened.as_ref().map(|o| &o.doc) {
        Some(Ok(doc)) => doc,
        Some(Err(_)) => return Some("read-only patch: see the reason".into()),
        None => return Some("select a patch first".into()),
    };
    if let Some(id) = state.held_voice.take() {
        audition::note_off(id);
    }
    let id = audition::note_on(doc);
    if doc.shape == ModShape::Adsr {
        state.held_voice = Some(id);
    }
    None
}

/// Picks up a mouse selection made in the list during [`draw`].
pub(super) fn after_draw(state: &mut State) {
    state.sync_selection();
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let text = |d: &mut RaylibDrawHandle, s: &str, x: f32, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
    };

    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Patches",
    );

    let info_y = PANEL_Y + 30.0;
    let dir_line = match &state.dir {
        Some(dir) => format!("patches: {}", dir.display()),
        None => "no project. Run `nekomata tools path/to/project`.".into(),
    };
    text(d, &dir_line, 30.0, info_y, theme::TEXT_DIM);

    let list_x = 30.0;
    let list_y = PANEL_Y + 70.0;
    let list_w = 360.0;
    let list_h = HINT_Y - list_y - 20.0;
    d.gui_list_view_ex(
        Rectangle::new(list_x, list_y, list_w, list_h),
        state.names.iter(),
        &mut state.scroll,
        &mut state.active,
        &mut state.focus,
    );
    if state.names.is_empty() {
        text(
            d,
            "no .lua files found",
            list_x + 10.0,
            list_y + 20.0,
            theme::TEXT_MUTED,
        );
    }

    let x = list_x + list_w + 40.0;
    let mut y = list_y;
    match &state.opened {
        None => text(d, "select a patch", x, y, theme::TEXT_MUTED),
        Some(opened) => {
            match &state.renaming {
                Some(typed) => text(d, &format!("rename to: {typed}_"), x, y, theme::ACCENT),
                None => text(d, &opened.name, x, y, theme::TEXT),
            }
            y += 40.0;
            match &opened.doc {
                Err(reason) => {
                    text(
                        d,
                        "read-only: this file isn't plain patch data.",
                        x,
                        y,
                        theme::DANGER,
                    );
                    y += 26.0;
                    text(d, &reason.0, x, y, theme::DANGER);
                }
                Ok(doc) => {
                    for line in summary(doc) {
                        text(d, &line, x, y, theme::TEXT_DIM);
                        y += 26.0;
                    }
                }
            }
        }
    }

    let hint = if state.renaming.is_some() {
        "type the new name   enter: rename   esc: cancel"
    } else if state.can_play {
        "up/down or W/S: select   space: play (hold for ADSR)   F2: rename"
    } else {
        "up/down or W/S: select   F2: rename   (no audio device: can't play)"
    };
    text(d, hint, 30.0, HINT_Y, theme::TEXT_MUTED);
}

/// The document's fields as text lines (`freq = 440`), in file order,
/// until the encoder screen lands.
fn summary(doc: &PatchDoc) -> Vec<String> {
    patch_doc::save(doc)
        .lines()
        .filter_map(|l| l.trim().strip_suffix(','))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_lua_files_in_the_patches_folder_by_name() {
        let dir = std::env::temp_dir().join(format!("nekomata-patches-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nested.lua")).unwrap();
        for file in ["jump.lua", "coin.lua", "notes.txt"] {
            std::fs::write(dir.join(file), "return {}").unwrap();
        }
        let names = patch_names(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["coin", "jump"]);
    }

    #[test]
    fn a_missing_patches_folder_lists_nothing() {
        assert!(patch_names(Path::new("/nonexistent/nekomata/patches")).is_empty());
    }
}

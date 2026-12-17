//! The Patterns tab's preview: playing the open pattern, or a loop cut
//! from its selected rows, through the pattern registry, with muted and
//! soloed tracks applied, and the playhead it shows.

use super::State;
use crate::audio_engine::{Bus, InstrumentOpts};
use crate::step_command::{CommandType, StepCommand};
use crate::tools::instrument_doc;
use crate::tools::pattern_doc::{Pattern, Selection, Step};
use std::collections::BTreeMap;
use std::path::Path;

impl State {
    /// Starts the preview from row `from`, replacing one already playing.
    pub(super) fn play(&mut self, from: usize) -> Option<String> {
        if self.can_play && self.files.read_only().is_some() {
            self.stop();
            return Some("read-only pattern: see the reason".into());
        }
        let pattern = self.pattern().map(|pattern| Pattern {
            // As if it had played down to `from`.
            bpm: pattern.tempo_before(from),
            ..pattern.clone()
        });
        let msg = self.play_pattern(pattern.as_ref(), from);
        self.apply_mutes();
        msg
    }

    /// Loops the selected rows (or the cursor's row) in the preview,
    /// replacing one already playing.
    pub(super) fn play_loop(&mut self) -> Option<String> {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        let rows = (selection.first_row, selection.last_row);
        let looped = self.pattern().map(|p| loop_rows(p, rows.0, rows.1));
        let msg = self.play_pattern(looped.as_ref(), 0);
        if self.playing.is_some() {
            self.loop_rows = Some(rows);
            self.apply_mutes();
        }
        msg
    }

    /// Plays `pattern` (the open one, or a loop cut from it) from row
    /// `from`.
    fn play_pattern(&mut self, pattern: Option<&Pattern>, from: usize) -> Option<String> {
        self.stop();
        if !self.can_play {
            return Some("no audio device".into());
        }
        let Some(pattern) = pattern else {
            return Some("pick a pattern first".into());
        };
        let Some(patches_dir) = &self.patches_dir else {
            return Some("no project".into());
        };
        match compile_preview(pattern, patches_dir) {
            Ok(compiled) => {
                let handle = crate::pattern_registry::compile_and_add(compiled);
                crate::pattern_registry::seek(handle, from);
                crate::pattern_registry::play(handle);
                self.playing = Some(handle);
                None
            }
            Err(msg) => Some(msg),
        }
    }

    /// Stops the preview and releases its voices.
    pub(super) fn stop(&mut self) {
        self.loop_rows = None;
        if let Some(p) = self.playing.take() {
            // The mixer releases its voices.
            crate::pattern_registry::stop(p);
        }
    }

    /// The grid row the named track plays, its own after a `HOP`, while
    /// the preview plays.
    pub(super) fn playhead(&self, track: &str) -> Option<usize> {
        let row = crate::pattern_registry::track_row(self.playing?, track)?;
        // A loop plays a cut of the rows from its first.
        Some(self.loop_rows.map_or(row, |(first, _)| first + row))
    }

    /// Silences the tracks that aren't audible in the playing preview (and
    /// gives the others their steps back).
    pub(super) fn apply_mutes(&self) {
        self.push_tracks(|_| true);
    }

    /// An edit changed the open pattern from `before`: sends the tracks it
    /// changed to the playing preview, so the next step plays them. Muted
    /// tracks stay silent.
    pub(super) fn edited(&self, before: &Pattern) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let changed: Vec<bool> = pattern
            .tracks
            .iter()
            .map(|t| {
                before
                    .tracks
                    .iter()
                    .find(|b| b.name == t.name)
                    .is_none_or(|b| b.steps != t.steps)
            })
            .collect();
        self.push_tracks(|i| changed[i]);
    }

    /// Sends the tracks `pushed` picks (by column) to the playing preview,
    /// cut to its loop and silenced when not audible.
    fn push_tracks(&self, pushed: impl Fn(usize) -> bool) {
        let (Some(handle), Some(pattern)) = (self.playing, self.pattern()) else {
            return;
        };
        // The preview plays the whole pattern, or a loop cut from it.
        let looped = self
            .loop_rows
            .map(|(first, last)| loop_rows(pattern, first, last));
        let pattern = looped.as_ref().unwrap_or(pattern);
        for (i, track) in pattern.tracks.iter().enumerate() {
            if !pushed(i) {
                continue;
            }
            let steps = if self.audible(i) {
                track.engine_steps()
            } else {
                vec![crate::pattern::Step::REST; track.steps.len()]
            };
            crate::pattern_registry::set_track_steps(handle, &track.name, steps);
        }
    }
}

/// The pattern `Ctrl+Space` loops: rows `first..=last` of every track,
/// looping, at the tempo the pattern has reached at `first`. A track that
/// ends inside the rows rests through the rest. A `HOP` goes to its row in
/// the loop; one to a row outside it does nothing.
pub(super) fn loop_rows(pattern: &Pattern, first: usize, last: usize) -> Pattern {
    let mut looped = pattern.clone();
    looped.looping = true;
    looped.bpm = pattern.tempo_before(first);
    for track in &mut looped.tracks {
        track.steps = (first..=last)
            .map(|row| {
                let step = track.steps.get(row).copied().unwrap_or(Step::REST);
                match step.cmd() {
                    Some(cmd) if cmd.kind == CommandType::Hop => {
                        let to = usize::from(cmd.value);
                        let cut = (first..=last).contains(&to).then(|| StepCommand {
                            value: (to - first) as u8,
                            ..cmd
                        });
                        step.with_cmd(cut).unwrap_or(step)
                    }
                    _ => step,
                }
            })
            .collect();
    }
    looped
}

/// The engine pattern the preview plays: `pattern`, its tracks in column
/// order, with each track's linked patch read from `patches_dir`, on the music bus. A link to a
/// patch that's missing or read-only is the reason it can't play.
pub(super) fn compile_preview(
    pattern: &Pattern,
    patches_dir: &Path,
) -> Result<crate::pattern::Pattern, String> {
    if pattern.tracks.is_empty() {
        return Err("the pattern has no tracks yet".into());
    }
    let mut steps = BTreeMap::new();
    let mut patches: BTreeMap<String, InstrumentOpts> = BTreeMap::new();
    for track in &pattern.tracks {
        let path = patches_dir.join(format!("{}.lua", track.patch));
        let text = std::fs::read_to_string(&path)
            .map_err(|_| format!("can't play: instrument `{}` is missing", track.patch))?;
        let patch = instrument_doc::load_in(&text, patches_dir.parent())
            .map_err(|r| format!("can't play: instrument `{}` is read-only: {r}", track.patch))?;
        patches.insert(track.name.clone(), patch.to_opts());
        steps.insert(track.name.clone(), track.engine_steps());
    }
    let order: Vec<String> = pattern.tracks.iter().map(|t| t.name.clone()).collect();
    crate::pattern::compile_multi_track_pattern_with_steps(
        &steps,
        pattern.bpm,
        pattern.steps_per_beat,
        &patches,
        pattern.looping,
        Bus::Music,
    )
    .and_then(|mut compiled| {
        // In column order, as `opts.order` gives `pattern.compile`.
        compiled.put_in_order(&order)?;
        Ok(compiled)
    })
    .map_err(|e| format!("can't play: {e}"))
}

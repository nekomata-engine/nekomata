//! The arrangement screen, driven key by key without a window.

use super::*;
use crate::song::Marker;
use std::path::Path;

const INSTRUMENT: &str = "return { model = synth.VIRTUAL_ANALOG }\n";

/// A project with instruments `bass` and `lead` and `songs/tune.lua`
/// holding `text`, opened in the tab; `can_play` with the global engine.
fn project(text: &str, can_play: bool) -> (tempfile::TempDir, State) {
    let dir = tempfile::tempdir().unwrap();
    let instruments = dir.path().join("instruments");
    std::fs::create_dir_all(&instruments).unwrap();
    std::fs::write(instruments.join("bass.lua"), INSTRUMENT).unwrap();
    std::fs::write(instruments.join("lead.lua"), INSTRUMENT).unwrap();
    std::fs::create_dir_all(dir.path().join("songs")).unwrap();
    std::fs::write(dir.path().join("songs/tune.lua"), text).unwrap();
    let state = State::new(Some(dir.path()), can_play);
    (dir, state)
}

fn opened(text: &str) -> (tempfile::TempDir, State) {
    project(text, false)
}

fn on_disk(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join("songs/tune.lua")).unwrap()
}

fn new_song() -> String {
    song_doc::save(&song_doc::new_song())
}

/// A song with two chains: `verse` (phrases `01` and `hook` -5) and
/// `tail` (`hook`), on two rows.
const SONG: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    [\"01\"] = { instrument = \"bass\", steps = { \"C4\", \"-\" } },
    hook = { instrument = \"bass\", steps = { \"E4\" } },
  },
  chains = {
    verse = { \"01\", { phrase = \"hook\", transpose = -5 } },
    tail = { \"hook\" },
  },
  rows = {
    { \"verse\", false, \"tail\" },
    { false, \"tail\" },
  },
}
";

fn keys(state: &mut State, keys: &[Arrange]) {
    for &key in keys {
        state.arrange(key);
    }
}

fn arrow(rows: isize, across: isize) -> Arrange {
    Arrange::Arrow {
        rows,
        across,
        shift: false,
    }
}

fn select(rows: isize, across: isize) -> Arrange {
    Arrange::Arrow {
        rows,
        across,
        shift: true,
    }
}

fn typed(state: &mut State, text: &str) {
    for c in text.chars() {
        state.arrange(Arrange::Char(c));
    }
}

/// Each row's song cells, `""` for an empty one.
fn grid(state: &State) -> Vec<Vec<String>> {
    state
        .song()
        .unwrap()
        .rows
        .iter()
        .map(|row| row.iter().map(|c| c.clone().unwrap_or_default()).collect())
        .collect()
}

/// Chain `name`'s chain entries, as `phrase` or `phrase+transpose`.
fn entries(state: &State, name: &str) -> Vec<String> {
    state
        .song()
        .unwrap()
        .chain(name)
        .unwrap()
        .entries
        .iter()
        .map(|e| match e.transpose {
            0 => e.phrase.clone(),
            t => format!("{}{t:+}", e.phrase),
        })
        .collect()
}

/// Runs `act` and returns the warnings it logged.
fn logged(act: impl FnOnce()) -> Vec<String> {
    crate::msg::take_warnings();
    act();
    crate::msg::take_warnings()
}

#[test]
fn a_song_built_with_the_keys_saves_and_reopens_unchanged() {
    let (dir, mut state) = opened(&new_song());
    assert_eq!(state.screen, Screen::Grid);
    // Enter on empty song cells: chains 01 and 02, each with a new phrase.
    keys(&mut state, &[Arrange::Enter, arrow(0, 1), Arrange::Enter]);
    assert_eq!(grid(&state), [["01", "02"]]);
    assert_eq!(entries(&state, "01"), ["01"]);
    assert_eq!(entries(&state, "02"), ["02"]);
    let phrase = state.song().unwrap().phrase("01").unwrap();
    assert_eq!(
        phrase.instrument.as_deref(),
        Some("bass"),
        "the project's first instrument, linked"
    );
    // Ctrl+Left on an empty song cell below picks the last chain, again
    // the first.
    keys(
        &mut state,
        &[
            arrow(1, 0),
            Arrange::Pick {
                fine: -1,
                coarse: 0,
            },
            arrow(0, -1),
            Arrange::Pick { fine: 1, coarse: 0 },
        ],
    );
    assert_eq!(grid(&state), [["01", "02"], ["01", "02"]]);
    // Into chain 02's pane: a second chain entry, transposed up an octave.
    keys(
        &mut state,
        &[
            arrow(-1, 1),
            Arrange::Enter,
            arrow(1, 0),
            Arrange::Enter,
            arrow(0, 1),
            Arrange::Pick { fine: 0, coarse: 1 },
            Arrange::Pick {
                fine: -1,
                coarse: 0,
            },
        ],
    );
    assert_eq!(state.screen, Screen::Chain);
    assert_eq!(entries(&state, "02"), ["02", "03+11"]);
    keys(&mut state, &[Arrange::Escape]);
    assert_eq!(state.screen, Screen::Grid);
    // Copy two rows of track 2 and paste them below.
    keys(
        &mut state,
        &[select(1, 0), Arrange::Copy, arrow(1, 0), Arrange::Paste],
    );
    assert_eq!(
        grid(&state),
        [["01", "02"], ["01", "02"], ["", "02"], ["", "02"]]
    );
    let text = on_disk(&dir);
    let reopened = State::new(Some(dir.path()), false);
    assert_eq!(reopened.song(), state.song());
    assert_eq!(song_doc::save(reopened.song().unwrap()), text);
    assert_eq!(song_doc::compile_problem(reopened.song().unwrap()), None);
}

#[test]
fn enter_goes_down_a_level_and_esc_back_up() {
    let (_dir, mut state) = opened(SONG);
    assert!(
        !state.takes_escape(),
        "Esc on the grid is the tools window's"
    );
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(state.screen, Screen::Chain);
    assert!(state.takes_escape());
    keys(&mut state, &[arrow(1, 0), Arrange::Enter]);
    assert_eq!(state.screen, Screen::Phrase);
    assert_eq!(state.phrase.as_deref(), Some("hook"));
    assert_eq!(
        state.opened_entries(),
        Some(vec!["01".to_string(), "hook".to_string()]),
        "the phrase screen's pane is the chain"
    );
    // PageUp steps through the chain's entries.
    assert!(state.step_entry(-1));
    assert_eq!(state.phrase.as_deref(), Some("01"));
    state.leave_phrase_screen();
    assert_eq!(state.screen, Screen::Chain);
    assert_eq!(state.arr.line, 0, "on the chain entry it came from");
    keys(&mut state, &[Arrange::Escape]);
    assert_eq!(state.screen, Screen::Grid);
    // A selection on the grid takes Esc first.
    keys(&mut state, &[select(1, 0)]);
    assert!(state.takes_escape());
    keys(&mut state, &[Arrange::Escape]);
    assert!(!state.takes_escape());
}

#[test]
fn typing_searches_names_by_prefix_and_enter_picks() {
    let text = SONG.replace(
        "tail = { \"hook\" },",
        "tail = { \"hook\" }, t2 = { \"hook\" }, x9 = { \"01\" },",
    );
    let (dir, mut state) = opened(&text);
    let before = on_disk(&dir);
    keys(&mut state, &[arrow(1, 0)]);
    typed(&mut state, "q");
    assert_eq!(
        state.arr.search, None,
        "a letter no name starts with is ignored"
    );
    typed(&mut state, "T");
    assert!(state.is_typing());
    assert_eq!(state.matches(), ["t2", "tail"]);
    keys(&mut state, &[arrow(1, 0)]);
    assert_eq!(state.arr.search.as_ref().unwrap().at, 1);
    typed(&mut state, "z");
    assert_eq!(state.arr.search.as_ref().unwrap().typed, "t");
    assert_eq!(on_disk(&dir), before, "nothing changes until Enter");
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(grid(&state)[1], ["tail", "tail"]);
    // The number keys type, Backspace takes one back, Esc cancels.
    typed(&mut state, "x9");
    assert_eq!(state.matches(), ["x9"]);
    keys(&mut state, &[Arrange::Backspace, Arrange::Escape]);
    assert_eq!(state.arr.search, None);
    assert_eq!(grid(&state)[1], ["tail", "tail"]);
    // On a chain entry's phrase column it searches phrases.
    keys(&mut state, &[arrow(-1, 0), Arrange::Enter]);
    typed(&mut state, "h");
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(entries(&state, "verse"), ["hook", "hook-5"]);
}

#[test]
fn ctrl_arrows_step_through_names_and_transposes() {
    let text = SONG.replace(
        "tail = { \"hook\" },",
        "tail = { \"hook\" }, a = { \"hook\" },",
    );
    let (_dir, mut state) = opened(&text);
    // a, tail, verse: Ctrl+Right steps forward by 1, Ctrl+Down back by 5.
    keys(&mut state, &[Arrange::Pick { fine: 1, coarse: 0 }]);
    assert_eq!(grid(&state)[0][0], "verse", "held at the last");
    keys(
        &mut state,
        &[Arrange::Pick {
            fine: 0,
            coarse: -1,
        }],
    );
    assert_eq!(grid(&state)[0][0], "a");
    keys(&mut state, &[Arrange::Pick { fine: 1, coarse: 0 }]);
    assert_eq!(grid(&state)[0][0], "tail");
    keys(
        &mut state,
        &[
            Arrange::Enter,
            arrow(0, 1),
            Arrange::Pick {
                fine: 0,
                coarse: -1,
            },
            Arrange::Pick { fine: 2, coarse: 0 },
        ],
    );
    assert_eq!(entries(&state, "tail"), ["hook-10"]);
    keys(
        &mut state,
        &[
            arrow(0, -1),
            Arrange::Pick {
                fine: -1,
                coarse: 0,
            },
        ],
    );
    assert_eq!(entries(&state, "tail"), ["01-10"]);
}

#[test]
fn renaming_a_chain_or_phrase_renames_it_everywhere() {
    let (_dir, mut state) = opened(SONG);
    keys(&mut state, &[arrow(0, 2), Arrange::Rename]);
    for _ in 0..4 {
        keys(&mut state, &[Arrange::Backspace]);
    }
    typed(&mut state, "Outro");
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(
        grid(&state),
        [vec!["verse", "", "outro"], vec!["", "outro"]]
    );
    keys(&mut state, &[Arrange::Enter, Arrange::Rename]);
    keys(&mut state, &[Arrange::Backspace; 4]);
    typed(&mut state, "riff");
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(entries(&state, "outro"), ["riff"]);
    assert_eq!(entries(&state, "verse"), ["01", "riff-5"]);
}

#[test]
fn clone_and_deep_clone_name_and_share_as_described() {
    let (_dir, mut state) = opened(SONG);
    // Rows 0-1 of tracks 1-3: verse, tail and tail.
    keys(&mut state, &[select(1, 2), Arrange::Clone { deep: false }]);
    assert_eq!(
        grid(&state),
        [vec!["verse_01", "", "tail_01"], vec!["", "tail_01"]]
    );
    assert_eq!(
        entries(&state, "verse_01"),
        ["01", "hook-5"],
        "phrases shared"
    );
    keys(&mut state, &[arrow(0, -1), Arrange::Clone { deep: true }]);
    assert_eq!(grid(&state)[1][1], "tail_02");
    assert_eq!(entries(&state, "tail_02"), ["hook_01"]);
    // On chain entries, Ctrl+D copies the phrase.
    keys(
        &mut state,
        &[
            arrow(-1, -1),
            Arrange::Enter,
            arrow(1, 0),
            Arrange::Clone { deep: false },
        ],
    );
    assert_eq!(entries(&state, "verse_01"), ["01", "hook_02-5"]);
    assert_eq!(entries(&state, "verse"), ["01", "hook-5"]);
}

#[test]
fn the_chain_pane_inserts_removes_pastes_and_moves_chain_entries() {
    let (_dir, mut state) = opened(SONG);
    keys(&mut state, &[Arrange::Enter, Arrange::Insert]);
    assert_eq!(entries(&state, "verse"), ["01", "01", "hook-5"]);
    keys(&mut state, &[arrow(2, 0), Arrange::Move { up: true }]);
    assert_eq!(entries(&state, "verse"), ["01", "hook-5", "01"]);
    assert_eq!(state.arr.line, 1, "the cursor moves with it");
    keys(&mut state, &[select(1, 0), Arrange::Copy, arrow(1, 0)]);
    assert_eq!(state.arr.line, 3, "the empty line");
    keys(&mut state, &[Arrange::Paste]);
    assert_eq!(
        entries(&state, "verse"),
        ["01", "hook-5", "01", "hook-5", "01"]
    );
    keys(&mut state, &[arrow(-2, 0), select(1, 0), Arrange::Cut]);
    assert_eq!(entries(&state, "verse"), ["01", "hook-5", "01"]);
    assert!(
        state.song().unwrap().phrase("hook").is_some(),
        "its phrase stays"
    );
    keys(&mut state, &[Arrange::Delete]);
    assert_eq!(entries(&state, "verse"), ["01", "01"]);
}

#[test]
fn every_refusal_leaves_the_song_unchanged_and_logs_one_line() {
    let full = SONG.replace(
        "tail = { \"hook\" },",
        &format!("tail = {{ {} }},", ["\"hook\""; 16].join(", ")),
    );
    let (dir, mut state) = opened(&full);
    let before = on_disk(&dir);
    let refused = |state: &mut State, setup: &[Arrange], key: Arrange| {
        keys(state, setup);
        let lines = logged(|| state.arrange(key));
        assert_eq!(lines.len(), 1, "{key:?} after {setup:?}: {lines:?}");
        assert_eq!(on_disk(&dir), before, "{key:?} changed the song");
    };
    // On an empty song cell.
    refused(&mut state, &[arrow(0, 1)], Arrange::Clone { deep: false });
    refused(&mut state, &[], Arrange::Clone { deep: true });
    refused(&mut state, &[], Arrange::Rename);
    // A move past the first row.
    refused(&mut state, &[arrow(0, -1)], Arrange::Move { up: true });
    // A rename to a name in use, or one the rules refuse.
    for name in ["tail", "Bad-1"] {
        keys(
            &mut state,
            &[Arrange::Rename, Arrange::Backspace, Arrange::Backspace],
        );
        keys(
            &mut state,
            &[Arrange::Backspace, Arrange::Backspace, Arrange::Backspace],
        );
        typed(&mut state, name);
        if name == "Bad-1" {
            // Typing drops what a name can't hold: `bad1` is fine, so
            // force one the rules refuse.
            state.arr.renaming.as_mut().unwrap().typed = "bad-1".into();
        }
        let lines = logged(|| state.arrange(Arrange::Enter));
        assert_eq!(lines.len(), 1, "rename to {name}: {lines:?}");
        assert_eq!(on_disk(&dir), before);
    }
    // The chain pane: the first entry moved up, the last down, deleting
    // or cutting every chain entry.
    refused(&mut state, &[Arrange::Enter], Arrange::Move { up: true });
    refused(&mut state, &[arrow(1, 0)], Arrange::Move { up: false });
    refused(&mut state, &[select(-1, 0)], Arrange::Delete);
    refused(&mut state, &[], Arrange::Cut);
    // A 17th chain entry.
    refused(
        &mut state,
        &[
            Arrange::Escape,
            Arrange::Escape,
            arrow(0, 2),
            Arrange::Enter,
        ],
        Arrange::Insert,
    );
    // Clone on the phrase screen.
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(state.screen, Screen::Phrase);
    let lines = logged(|| state.press(Key::Clone));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(on_disk(&dir), before);
    assert_eq!(state.toast, None, "refusals show nothing");
}

#[test]
fn a_paste_cut_short_logs_how_many_it_dropped() {
    let (_dir, mut state) = opened(SONG);
    keys(&mut state, &[select(0, 2), Arrange::Copy, arrow(1, 4)]);
    let lines = logged(|| state.arrange(Arrange::Paste));
    assert_eq!(lines, ["songs: paste: 1 song cell past track 8 dropped"]);
    assert_eq!(grid(&state)[1], ["", "tail", "", "", "", "", "verse"]);
    keys(
        &mut state,
        &[arrow(-1, -6), Arrange::Enter, select(1, 0), Arrange::Copy],
    );
    keys(&mut state, &[Arrange::Paste]);
    for _ in 0..13 {
        keys(&mut state, &[Arrange::Insert]);
    }
    assert_eq!(entries(&state, "verse").len(), 15);
    keys(&mut state, &[arrow(20, 0)]);
    assert_eq!(state.arr.line, 15);
    let lines = logged(|| state.arrange(Arrange::Paste));
    assert_eq!(lines, ["songs: paste: 1 chain entry past line 16 dropped"]);
    assert_eq!(entries(&state, "verse").len(), 16);
}

#[test]
fn a_song_that_doesnt_compile_opens_read_only_drawn_and_refusing_edits() {
    let broken = SONG.replace("tail = { \"hook\" }", "tail = { \"gone\" }");
    let (dir, mut state) = opened(&broken);
    let read_only = state.files.read_only().expect("read-only");
    assert_eq!(
        read_only.refusal(),
        "read-only: chain 'tail': entry 1: unknown phrase 'gone'"
    );
    assert_eq!(state.view().unwrap().rows.len(), 2, "the song still drawn");
    let pick = Arrange::Pick { fine: 1, coarse: 0 };
    for key in [Arrange::Delete, pick, Arrange::Clone { deep: false }] {
        let lines = logged(|| state.arrange(key));
        assert_eq!(lines.len(), 1, "{key:?}: {lines:?}");
        assert!(lines[0].contains("read-only: "), "{lines:?}");
    }
    assert_eq!(on_disk(&dir), broken);
    // Fixed on disk, it reloads.
    let path = dir.path().join("songs/tune.lua");
    std::fs::write(&path, SONG).unwrap();
    crate::vfs::touch(
        &path,
        std::time::SystemTime::now() + std::time::Duration::from_secs(5),
    );
    state.sync(0.0);
    assert!(state.files.read_only().is_none());
    keys(&mut state, &[Arrange::Delete]);
    assert_eq!(grid(&state)[0], ["", "", "tail"]);
}

#[test]
fn undo_takes_back_arrangement_edits_one_by_one() {
    let (dir, mut state) = opened(SONG);
    let song = || song_doc::load(&on_disk(&dir)).unwrap();
    let mut seen = vec![song()];
    let steps: &[&[Arrange]] = &[
        &[arrow(2, 0), Arrange::Enter],
        &[arrow(-2, 0), Arrange::Clone { deep: true }],
        &[Arrange::Delete],
        &[
            arrow(1, 1),
            Arrange::Rename,
            Arrange::Char('x'),
            Arrange::Enter,
        ],
    ];
    for step in steps {
        keys(&mut state, step);
        let now = song();
        assert_ne!(seen.last(), Some(&now), "{step:?}");
        seen.push(now);
    }
    for before in seen.iter().rev().skip(1) {
        state.press(Key::Undo);
        assert_eq!(&song(), before);
    }
}

/// Track 1 plays two one-step phrases a row, track 2 one (`b`); at 60
/// bpm, one step a beat, track 2 runs a row ahead each beat.
const DRIFTING: &str = "\
return {
  bpm = 60,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    a = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\" } },
    b = { steps_per_beat = 1, instrument = \"bass\", steps = { \"E4\" } },
  },
  chains = { two = { \"a\", \"b\" }, one = { \"b\" } },
  rows = {
    { \"two\", \"one\" }, { \"two\", \"one\" }, { \"two\", \"one\" }, { \"two\", \"one\" },
  },
}
";

/// Samples in a beat.
const BEAT: usize = crate::synth::SAMPLE_RATE as usize;

/// `text` opened in a project whose `bass` is a real instrument, able to
/// play on the global engine (hold its lock).
fn playable(text: &str) -> (tempfile::TempDir, State) {
    crate::song_registry::stop_all();
    let (dir, _) = project(text, false);
    let band = Path::new("examples/band/instruments/bass.lua");
    std::fs::write(
        dir.path().join("instruments/bass.lua"),
        std::fs::read_to_string(band).unwrap(),
    )
    .unwrap();
    let state = State::new(Some(dir.path()), true);
    (dir, state)
}

/// Renders `samples` of the global engine, a buffer at a time.
fn render(samples: usize) {
    let mut left = samples;
    while left > 0 {
        let n = left.min(512);
        let _ = crate::audio_engine::engine().render_for_test(n);
        left -= n;
    }
}

#[test]
fn with_follow_the_phrase_screen_tracks_the_playing_chain_entry() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    let (_dir, mut state) = playable(DRIFTING);
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    keys(&mut state, &[Arrange::Enter, Arrange::Enter]);
    assert_eq!(state.screen, Screen::Phrase);
    assert_eq!(state.plays, Some(Plays::Song), "opening plays on");
    assert_eq!(state.phrase.as_deref(), Some("a"));
    render(BEAT / 2);
    state.sync(0.0);
    assert_eq!(state.playhead(), Some(0), "its chain entry plays");
    render(BEAT);
    state.sync(0.0);
    assert_eq!(state.phrase.as_deref(), Some("a"), "Follow is off");
    assert_eq!(state.playhead(), None, "another chain entry plays");
    state.arr.follow = true;
    state.sync(0.0);
    assert_eq!(state.phrase.as_deref(), Some("b"));
    assert_eq!(state.arr.opened.as_ref().unwrap().entry, 1);
    render(BEAT);
    state.sync(0.0);
    let opened = state.arr.opened.clone().unwrap();
    assert_eq!((opened.row, opened.entry), (1, 0));
    assert_eq!(state.playhead(), Some(0));
    crate::song_registry::stop_all();
}

#[test]
fn each_tracks_playhead_shows_the_songs_row_and_its_own_chain_entry() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    crate::song_registry::stop_all();
    let (_dir, mut state) = playable(DRIFTING);
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    assert_eq!(state.toast, None);
    assert_eq!(state.plays, Some(Plays::Song));
    let at = |state: &State, t| state.track_position(t).map(|p| (p.row, p.entry));
    render(BEAT + BEAT / 2);
    assert_eq!(
        (at(&state, 0), at(&state, 1)),
        (Some((0, 1)), Some((0, 0))),
        "the shorter chain repeats in its row"
    );
    state.sync(0.0);
    assert_eq!(state.arr.row, 0, "the cursor follows its track's playhead");
    assert_eq!(state.playing_entry(), Some(1));
    render(2 * BEAT);
    assert_eq!((at(&state, 0), at(&state, 1)), (Some((1, 1)), Some((1, 0))));
    state.sync(0.0);
    assert_eq!(state.arr.row, 1);
    // From the cursor's row: each track starts there.
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    assert_eq!(state.playing, None, "Space stops");
    keys(
        &mut state,
        &[arrow(1, 1), Arrange::Play { from_cursor: true }],
    );
    assert_eq!((at(&state, 0), at(&state, 1)), (Some((2, 0)), Some((2, 0))));
    // On the chain pane, Space plays the chain alone.
    keys(
        &mut state,
        &[Arrange::Play { from_cursor: false }, Arrange::Enter],
    );
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    assert_eq!(state.plays, Some(Plays::Chain("one".into())));
    crate::song_registry::stop_all();
}

#[test]
fn a_file_with_no_song_to_draw_still_says_why() {
    let (_dir, state) = project("return { 1, 2, 3 }\n", false);
    assert!(state.view().is_none());
    let (line, color) = bottom_line(&state).unwrap();
    assert_eq!(
        line,
        "read-only: it has a number key; a song file's fields are named"
    );
    assert_eq!(color, theme::DANGER);
}

#[test]
fn every_hint_line_and_the_chain_pane_fit_the_panel() {
    let font = crate::font::bundled_for_measuring();
    let width = |s: &str| font.measure_text(s, super::super::SMALL, 0.0).x;
    for hint in HINTS {
        assert!(width(hint) <= PANEL_W - 20.0, "{hint}: {}", width(hint));
    }
    // A chain entry: number, an 8-character name, a transpose.
    const { assert!(PANE_W >= (4 + 9 + 5) as f32 * CHAR_W) };
    assert!(PLAY_X + width("chain abcdefgh") <= PANEL_X + PANEL_W);
    assert!(PLAY_X + width("song 59:59 999.99bpm") <= PANE_X + PANE_W);
    const { assert!(rows_shown() >= 16) };
}

#[test]
fn selecting_a_place_in_the_overview_moves_the_cursor_and_panes_to_what_plays_there() {
    // Track 1 plays `verse`: `01` (2 steps, half a beat), then `hook`.
    let (_dir, mut state) = opened(SONG);
    state.select_in_overview(0, 0.3);
    assert_eq!((state.arr.row, state.arr.track), (0, 0));
    assert_eq!(state.screen, Screen::Chain);
    assert_eq!(state.arr.line, 0);
    assert_eq!(state.phrase.as_deref(), Some("01"));
    assert_eq!(state.cursor, 1, "the step that plays there");
    state.select_in_overview(0, 0.6);
    assert_eq!(state.arr.line, 1);
    assert_eq!(state.phrase.as_deref(), Some("hook"));
    keys(&mut state, &[Arrange::Enter]);
    assert_eq!(state.screen, Screen::Phrase);
    let opened = state.arr.opened.clone().unwrap();
    assert_eq!((opened.chain.as_str(), opened.entry), ("verse", 1));
    // Track 3 plays `tail`; track 2 plays nothing, so nothing moves.
    state.leave_phrase_screen();
    state.select_in_overview(2, 0.1);
    assert_eq!((state.arr.row, state.arr.track), (0, 2));
    assert_eq!(state.phrase.as_deref(), Some("hook"));
    state.select_in_overview(1, 0.1);
    assert_eq!((state.arr.row, state.arr.track), (0, 2));
}

#[test]
fn the_overview_follows_the_playhead_from_the_row_the_song_plays_from() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    let (_dir, mut state) = playable(DRIFTING);
    assert_eq!(state.overview_playhead(), None, "nothing plays");
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    render(BEAT + BEAT / 2);
    state.sync(0.0);
    assert_eq!(state.overview_playhead(), Some(1.0));
    render(2 * BEAT);
    state.sync(0.0);
    assert_eq!(state.overview_playhead(), Some(3.0));
    // From row 2, the overview starts there.
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    state.arr.row = 2;
    keys(&mut state, &[Arrange::Play { from_cursor: true }]);
    let layout = state.overview().unwrap();
    assert_eq!(layout.tracks[0][0].row, 2);
    render(BEAT / 2);
    state.sync(0.0);
    assert_eq!(state.overview_playhead(), Some(0.0));
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    state.sync(0.0);
    assert_eq!(state.overview_playhead(), None, "stopped");
    assert_eq!(state.overview().unwrap().tracks[0][0].row, 0);
    crate::song_registry::stop_all();
}

/// Rows 0 to 3 each play a one-beat chain on track 1, at 60 bpm: row 1
/// has a loop start, row 2 a loop back; row 3 is a section of its own.
const SECTIONS: &str = "\
return {
  bpm = 60,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = { n = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\" } } },
  chains = { a = { \"n\" }, b = { \"n\" }, c = { \"n\" }, d = { \"n\" } },
  rows = {
    { \"a\" }, { \"b\", loop_start = true }, { \"c\", loop_back = true },
    { \"d\", loop_start = true, loop_back = true },
  },
}
";

#[test]
fn shift_space_plays_from_the_cursors_row_and_the_cursor_follows_a_loop_back() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    let (_dir, mut state) = playable(SECTIONS);
    // The cursor on track 2, which plays nothing: it follows the song's row.
    keys(
        &mut state,
        &[arrow(2, 1), Arrange::Play { from_cursor: true }],
    );
    assert_eq!(state.toast, None);
    let handle = state.playing.unwrap();
    assert_eq!(
        crate::song_registry::row(handle),
        Some(2),
        "from the cursor's row"
    );
    render(BEAT / 2);
    state.sync(0.0);
    assert_eq!((state.arr.row, state.overview_playhead()), (2, Some(0.0)));
    render(BEAT);
    state.sync(0.0);
    assert_eq!(state.arr.row, 1, "back to the loop start");
    assert_eq!(state.overview_playhead(), Some(1.0));
    render(BEAT);
    state.sync(0.0);
    assert_eq!((state.arr.row, state.overview_playhead()), (2, Some(2.0)));
    render(BEAT);
    state.sync(0.0);
    assert_eq!(
        (state.arr.row, state.overview_playhead()),
        (1, Some(1.0)),
        "round again"
    );
    crate::song_registry::stop_all();
}

#[test]
fn shift_space_below_the_songs_last_row_says_so_as_song_play_would() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    let (_dir, mut state) = playable(SECTIONS);
    keys(
        &mut state,
        &[arrow(5, 0), Arrange::Play { from_cursor: true }],
    );
    assert_eq!(state.playing, None);
    assert_eq!(
        state.toast.as_deref(),
        Some("can't play: row 5 is past the song's 4 rows (0 to 3)")
    );
}

#[test]
fn the_cursor_and_the_overview_follow_a_jump() {
    let _guard = crate::audio_engine::lock_engine_for_test();
    let (_dir, mut state) = playable(SECTIONS);
    keys(&mut state, &[Arrange::Play { from_cursor: false }]);
    render(BEAT / 2);
    state.sync(0.0);
    assert!(!state.overview().unwrap().holds_row(3));
    crate::song_registry::jump(state.playing.unwrap(), 3).unwrap();
    render(BEAT);
    state.sync(0.0);
    assert_eq!(state.arr.row, 3);
    let layout = state.overview().unwrap();
    assert_eq!(layout.rows[0].row, 3, "laid out afresh from the jump's row");
    assert_eq!(state.overview_playhead(), Some(0.0));
    crate::song_registry::stop_all();
}

#[test]
fn the_clear_unused_field_and_toast_count_what_goes() {
    let unused = |chains: usize, phrases: usize| song_doc::Unused {
        chains: vec!["c".into(); chains],
        phrases: vec!["p".into(); phrases],
    };
    assert_eq!(unused_counts(&unused(2, 5)).as_deref(), Some("2 ch 5 ph"));
    assert_eq!(unused_counts(&unused(0, 3)).as_deref(), Some("3 ph"));
    assert_eq!(unused_counts(&unused(0, 0)), None);
    assert_eq!(removed_toast(&unused(2, 5)), "removed 2 chains, 5 phrases");
    assert_eq!(removed_toast(&unused(0, 1)), "removed 1 phrase");
}

#[test]
fn clear_unused_sits_between_the_play_readout_and_space() {
    // The longest PLAY readout: `chain <8 characters> 99:59 999.9bpm`.
    let play_end = PLAY_X + "chain abcdefgh 99:59 999.9bpm".len() as f32 * CHAR_W;
    let field = clear_unused_field();
    assert!(
        play_end < field.x,
        "PLAY ends at {play_end}, the field starts at {}",
        field.x
    );
    let counts = unused_counts(&song_doc::Unused {
        chains: vec!["c".into(); 99],
        phrases: vec!["p".into(); 99],
    })
    .unwrap();
    assert!(
        counts.len() <= CLEAR_UNUSED.len(),
        "{counts} fits under the label"
    );
    assert!(
        field.x + field.width < SPACE_X,
        "the field ends before SPACE"
    );
}

/// Row `row`'s row markers as the row-number column shows them.
fn marks(state: &State, row: usize) -> String {
    let m = state.song().unwrap().markers_at(row);
    Marker::ALL
        .into_iter()
        .filter(|k| k.on(m))
        .map(Marker::glyph)
        .collect()
}

#[test]
fn ctrl_l_b_and_e_toggle_the_cursor_rows_markers_and_a_letter_still_searches() {
    let (dir, mut state) = opened(SONG);
    keys(
        &mut state,
        &[
            arrow(1, 0),
            Arrange::Marker(Marker::LoopStart),
            Arrange::Marker(Marker::LoopBack),
            Arrange::Marker(Marker::Stop),
        ],
    );
    assert_eq!(marks(&state, 1), "[]■");
    assert_eq!(marks(&state, 0), "");
    assert!(
        on_disk(&dir)
            .contains("{ false, \"tail\", loop_start = true, loop_back = true, stop = true }"),
        "{}",
        on_disk(&dir)
    );
    keys(&mut state, &[Arrange::Marker(Marker::LoopStart)]);
    assert_eq!(marks(&state, 1), "]■", "a second press takes it off");
    state.press(Key::Undo);
    assert_eq!(marks(&state, 1), "[]■", "one undo a toggle");
    // A plain letter still starts a name search, and toggles nothing.
    let before = on_disk(&dir);
    typed(&mut state, "t");
    assert_eq!(
        state.arr.search.as_ref().map(|s| s.typed.as_str()),
        Some("t")
    );
    assert_eq!(on_disk(&dir), before);
}

#[test]
fn a_marker_toggle_that_leaves_a_loop_with_no_chain_is_refused_and_logged() {
    let (dir, mut state) = opened(SONG);
    keys(
        &mut state,
        &[arrow(2, 0), Arrange::Marker(Marker::LoopStart)],
    );
    let before = on_disk(&dir);
    let lines = logged(|| state.arrange(Arrange::Marker(Marker::LoopBack)));
    assert_eq!(
        lines,
        ["songs: row 2: the loop back to row 2 plays no chain"]
    );
    assert_eq!(on_disk(&dir), before);
    assert_eq!(marks(&state, 2), "[");
}

#[test]
fn insert_adds_a_row_and_ctrl_delete_deletes_the_selected_rows_with_their_markers() {
    let (dir, mut state) = opened(SONG);
    keys(
        &mut state,
        &[
            arrow(1, 0),
            Arrange::Marker(Marker::LoopBack),
            Arrange::Insert,
        ],
    );
    assert_eq!(
        grid(&state),
        [vec!["verse", "", "tail"], vec![], vec!["", "tail"]]
    );
    assert_eq!(marks(&state, 2), "]", "the marker moved with its row");
    assert_eq!(state.arr.row, 1, "the cursor stays on the new row");
    keys(&mut state, &[select(1, 0), Arrange::DeleteRows]);
    assert_eq!(grid(&state), [vec!["verse", "", "tail"]]);
    assert!(!on_disk(&dir).contains("loop_back"));
    assert_eq!(state.arr.row, 1);
    assert_eq!(state.arr.anchor, None);
    state.press(Key::Undo);
    assert_eq!(marks(&state, 2), "]", "one undo puts both rows back");
}

#[test]
fn a_click_on_a_marker_slot_in_the_row_number_column_toggles_it() {
    for shown in [0, 7] {
        let number_end = GRID_X + 3.0 * CHAR_W;
        for marker in Marker::ALL {
            let slot = marker_slot(shown, marker);
            let centre = Vector2::new(slot.x + slot.width / 2.0, slot.y + slot.height / 2.0);
            assert_eq!(marker_at(centre), Some((shown, marker)));
            assert!(slot.x >= number_end, "{marker:?} clear of the row number");
            assert!(slot.x + slot.width <= song_cell_rect(shown, 0).x);
        }
        let number = Vector2::new(GRID_X + CHAR_W, ROWS_Y + shown as f32 * ROW_H + 4.0);
        assert_eq!(marker_at(number), None);
    }
    let (_dir, mut state) = opened(SONG);
    state.arr.first_row = 1;
    state.click_marker(0, Marker::Stop);
    assert_eq!(marks(&state, 1), "■", "the row shown first is row 1");
    assert_eq!(state.screen, Screen::Grid);
}

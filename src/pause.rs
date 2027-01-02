//! Pause menu. Pico-8-style overlay with multiple "scenes" stacked:
//!
//! - **Top** — main item list (Continue, Settings sub-menu, Clear
//!   Save, Reset, Quit). See `pause/top.rs`.
//! - **SettingsMenu** — Settings sub-menu (Music, SFX, Fullscreen,
//!   Input). See `pause/settings_menu.rs`.
//! - **InputMenu** — Input sub-menu (Test Input / Configure Keys /
//!   Configure Gamepad). See `pause/input_menu.rs`.
//! - **InputTester** — visual D-pad / button tester + binding table.
//!   See `pause/input_tester.rs`.
//! - **KeyConfig** — Pico-8-style sequential key capture. See
//!   `pause/key_config.rs`.
//! - **PadConfig** — Pico-8-style sequential gamepad button capture
//!   for every action shown (the left stick keeps firing the directions).
//!   See `pause/pad_config.rs`.
//! - **ConfirmClearSave** — yes/no dialog. See `pause/confirm_clear.rs`.
//!
//! This file owns the public surface (`PauseMenu`, `PauseAction`),
//! the `View` enum that dispatches between scenes, the input bundling
//! (`pause/inputs.rs`) that lets `update_with` be a pure transition,
//! and the integration tests that drive navigation across scenes.
//!
//! Side effects (settings write, fullscreen toggle, `_init`, save
//! clear, quit, keymap write, pad_map write) are emitted as
//! `PauseAction` and applied by the session. That keeps this module
//! session-handle-free and makes the navigation testable without a
//! raylib window.

mod capture;
mod confirm_clear;
mod grid;
mod input_menu;
mod input_tester;
mod inputs;
mod key_config;
mod pad_config;
mod rows;
mod settings_menu;
mod top;
mod volume;

use crate::controller::{AnalogHistory, ControllerFrame};
use crate::input::{ACTION_COUNT, GamepadFamily};
use crate::keymap::{self, Keymap};
use crate::pad_map::PadMap;
use crate::palette;
use crate::palette::Pal;
#[cfg(test)]
use crate::settings::Settings;
use crate::shown_actions::ShownActions;
#[cfg(test)]
use crate::touch_overlay::OverlayPresses;
use crate::ui_scale::UiScreen;
use inputs::{
    CaptureInputs, KeyConfigInputs, MenuInputs, PadConfigInputs, QueuedKeys, pad_config_inputs,
    read_inputs, snapshot_tester,
};
pub use inputs::{Maps, PauseFrame, TouchPresses, tap_y};
use key_config::{KeyConfigState, is_reserved_key};
use rows::{BODY_Y, Rows, TITLE_Y};
use sola_raylib::prelude::*;

/// Transitions emitted by the menu and applied by the session.
/// Anything touching the session, audio, or disk goes through here.
#[derive(Debug, Clone, PartialEq)]
pub enum PauseAction {
    Resume,
    SetMusicVolume(f32),
    SetSfxVolume(f32),
    ToggleFullscreen,
    ResetGame,
    ClearSave,
    SetKeymap(Keymap),
    SetGamepadMap(PadMap),
    /// Player selected a Lua-registered `neko.menu_item` row. The
    /// index points into the snapshot of menu_item labels that was
    /// passed into `update` for the frame, which mirrors the
    /// session-side menu_items store.
    FireMenuItem(usize),
    /// Desktop-only. Web hides the menu item (emscripten's main loop
    /// can't exit) and so does Android (the system closes apps), so the
    /// variant is never constructed there.
    #[cfg_attr(not(desktop), allow(dead_code))]
    Quit,
}

/// Internal state machine. Every scene is a `View` variant; the
/// `update_with` dispatcher routes inputs to the matching scene's
/// `handle_*`, and `draw` routes to its `draw_*`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Top,
    /// Sub-menu under Top: bundles every "tweakable" so the Top list
    /// stays short (Continue + destructive actions + Quit). Holds
    /// Music, SFX, Fullscreen, and the Input sub-menu entry.
    SettingsMenu,
    /// Sub-menu under Settings: Test Input, Configure Keys, Configure
    /// Gamepad. Splitting these out keeps the Tester from intercepting
    /// BTN1/BTN2.
    InputMenu,
    InputTester,
    KeyConfig,
    PadConfig,
    ConfirmClearSave,
}

/// In-flight Pad Config capture. Mutated as the player presses gamepad
/// buttons; emitted via `PauseAction::SetGamepadMap` on completion.
/// Stored at the parent module so `pad_config.rs` and the integration
/// tests can both reach it.
#[derive(Debug, Clone)]
pub(crate) struct PadConfigState {
    pub staging: PadMap,
    /// Index of the action currently awaiting a button press: one that is
    /// shown.
    pub action_index: usize,
}

pub struct PauseMenu {
    pub open: bool,
    last_open: bool,
    /// The open state last handed out by [`Self::take_open_change`].
    reported_open: bool,
    view: View,
    top_selected: usize,
    settings_menu_selected: usize,
    input_menu_selected: usize,
    confirm_selected: usize,
    /// Drives the active-item indicator's sin oscillation.
    time: f32,
    /// `action_down` snapshot for `draw` to light the Tester rects
    /// without holding a raylib handle.
    tester_input: [bool; ACTION_COUNT],
    /// Capture state while in `View::KeyConfig`; `None` otherwise.
    key_config: Option<KeyConfigState>,
    /// Capture state while in `View::PadConfig`; `None` otherwise.
    pad_config: Option<PadConfigState>,
    /// Whether a finger made the most recent press, so the hint footer
    /// fits (see [`touch_pressed_last`]). Starts true on Android, which
    /// always has a touch screen.
    touch_last: bool,
    /// The actions the input screens show, and their names.
    actions: ShownActions,
}

impl PauseMenu {
    /// `actions` are the ones the input screens show.
    pub fn new(actions: ShownActions) -> Self {
        Self {
            open: false,
            last_open: false,
            reported_open: false,
            view: View::Top,
            top_selected: 0,
            settings_menu_selected: 0,
            input_menu_selected: 0,
            confirm_selected: 0,
            time: 0.0,
            tester_input: [false; ACTION_COUNT],
            key_config: None,
            pad_config: None,
            touch_last: cfg!(android),
            actions,
        }
    }

    /// Whether a finger made the most recent press.
    pub fn touch_pressed_last(&self) -> bool {
        self.touch_last
    }

    /// `touch` is what fingers did this frame. On the touch overlay, the
    /// pause button toggles the menu, the d-pad and BTN1/BTN2 navigate
    /// it, and held buttons light up the Input Tester. Off it, a tap
    /// picks the row under it.
    pub fn update(
        &mut self,
        rl: &mut RaylibHandle,
        frame: PauseFrame<'_>,
        controls: &ControllerFrame,
        history: &AnalogHistory,
        touch: TouchPresses<'_>,
        dt: f32,
    ) -> Option<PauseAction> {
        let device_inputs = read_inputs(rl, controls, &frame.maps.bindings, history, self.open);
        self.touch_last = touch_pressed_last(self.touch_last, &device_inputs, touch);

        let keys = QueuedKeys::take(rl);
        let menu_inputs = MenuInputs {
            system_back: keys.has_system_back(),
            tap_y: touch.tap_y,
            ..device_inputs.with_overlay(touch.overlay)
        };

        // Snapshot the held actions so `draw` doesn't need `rl`.
        self.tester_input =
            snapshot_tester(controls, &frame.maps.bindings, history, touch.overlay.held);

        // Key Config takes the first supported, non-reserved key.
        let captured_key = keys
            .keys()
            .find(|k| !is_reserved_key(*k) && keymap::key_label(*k).is_some())
            .filter(|_| self.view == View::KeyConfig);
        let kc = KeyConfigInputs {
            captured_key,
            delete: rl.is_key_pressed(KeyboardKey::KEY_DELETE),
            backspace: rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE),
        };

        // Only scan gamepad buttons while in PadConfig so presses on
        // other views aren't silently consumed. Select is bindable, so
        // undo is Backspace or a stick click (both reserved).
        let pc = if self.view == View::PadConfig {
            pad_config_inputs(
                controls,
                history,
                rl.is_key_pressed(KeyboardKey::KEY_DELETE),
                rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE),
            )
        } else {
            PadConfigInputs::default()
        };

        self.update_with(menu_inputs, frame, CaptureInputs { kc, pc }, dt)
    }

    /// Pure transition; tests drive this without a raylib handle.
    fn update_with(
        &mut self,
        inputs: MenuInputs,
        frame: PauseFrame<'_>,
        cap: CaptureInputs,
        dt: f32,
    ) -> Option<PauseAction> {
        let PauseFrame {
            settings,
            maps,
            menu_items,
            screen,
        } = frame;
        let CaptureInputs { kc, pc } = cap;
        // Backspace acts as a toggle (back out one level), except in
        // capture views where it undoes the last binding.
        let capturing = matches!(self.view, View::KeyConfig | View::PadConfig);
        let inputs = MenuInputs {
            toggle: inputs.toggle || inputs.system_back || (inputs.backspace && !capturing),
            ..inputs
        };
        self.last_open = self.open;
        self.time += dt;

        if !self.open {
            if inputs.toggle {
                self.show();
            }
            return None;
        }

        // Pad Config claims gamepad Start as its reset gesture (the
        // gamepad-side counterpart to keyboard DEL): wipe every override
        // and drop back to the Tester. Has to fire before the central
        // toggle dispatcher, since `read_inputs` folds Start into
        // `toggle` too. Esc / P in Pad Config still cancel without
        // resetting because `start_press` is gamepad-only.
        if inputs.start_press && self.view == View::PadConfig {
            self.view = View::InputTester;
            self.pad_config = None;
            return Some(PauseAction::SetGamepadMap(PadMap::default()));
        }

        // Toggle (Esc/P/Start/Back) climbs one level: Top closes the menu,
        // sub-views return to parent. Consistent so the player never
        // has to learn a per-view rule. (Enter only opens; once
        // inside, it routes to `btn1` instead of climbing.)
        if inputs.toggle {
            return match self.view {
                View::Top => {
                    self.close();
                    Some(PauseAction::Resume)
                }
                View::SettingsMenu => {
                    self.view = View::Top;
                    None
                }
                View::InputMenu => {
                    self.view = View::SettingsMenu;
                    None
                }
                View::InputTester => {
                    self.view = View::InputMenu;
                    None
                }
                View::KeyConfig => {
                    self.view = View::InputMenu;
                    self.key_config = None;
                    None
                }
                View::PadConfig => {
                    self.view = View::InputMenu;
                    self.pad_config = None;
                    None
                }
                View::ConfirmClearSave => {
                    self.view = View::Top;
                    None
                }
            };
        }

        let inputs = self.pick_tapped_row(inputs, menu_items.len(), screen);
        match self.view {
            View::Top => self.handle_top(inputs, menu_items),
            View::SettingsMenu => self.handle_settings_menu(inputs, settings),
            View::InputMenu => self.handle_input_menu(inputs, maps.keymap, maps.pad_map),
            View::InputTester => self.handle_input_tester(inputs),
            View::KeyConfig => self.handle_key_config(inputs, kc),
            View::PadConfig => self.handle_pad_config(inputs, pc),
            View::ConfirmClearSave => self.handle_confirm_clear(inputs),
        }
    }

    /// Turns a tap on a row into choosing it: the row becomes the
    /// selected one and BTN1 goes down. A tap on no row does nothing.
    ///
    /// Clear Save's "Yes" only gets selected by its first tap, and the
    /// next one confirms: it sits where Clear Save Data was, so a double
    /// tap there would otherwise wipe the save.
    fn pick_tapped_row(
        &mut self,
        inputs: MenuInputs,
        menu_item_count: usize,
        screen: UiScreen,
    ) -> MenuInputs {
        let Some(y) = inputs.tap_y else {
            return inputs;
        };
        let selected = match self.view {
            View::Top => &mut self.top_selected,
            View::SettingsMenu => &mut self.settings_menu_selected,
            View::InputMenu => &mut self.input_menu_selected,
            View::ConfirmClearSave => &mut self.confirm_selected,
            View::InputTester | View::KeyConfig | View::PadConfig => return inputs,
        };
        let row =
            Rows::of(self.view, menu_item_count).and_then(|rows| rows.at(screen.y_from_game(y)));
        let Some(row) = row else {
            return inputs;
        };
        let was_selected = std::mem::replace(selected, row) == row;
        MenuInputs {
            btn1: inputs.btn1 || was_selected || row == 0 || self.view != View::ConfirmClearSave,
            ..inputs
        }
    }

    /// Closes the menu and resets it to a fresh top-view state.
    pub fn close(&mut self) {
        self.open = false;
        self.view = View::Top;
        self.key_config = None;
        self.pad_config = None;
    }

    /// `Some(open)` when the menu opened or closed since the last call,
    /// `None` otherwise. Compares levels rather than reading the
    /// `update` edge, so a [`Self::close`] made before this frame's
    /// `update` (the F5 / Ctrl+R reset) is still reported.
    pub fn take_open_change(&mut self) -> Option<bool> {
        (self.open != self.reported_open).then(|| {
            self.reported_open = self.open;
            self.open
        })
    }

    /// Opens the menu on its first row.
    pub fn show(&mut self) {
        self.open = true;
        self.view = View::Top;
        self.top_selected = 0;
        self.key_config = None;
        self.pad_config = None;
    }

    pub fn just_closed(&self) -> bool {
        !self.open && self.last_open
    }

    pub fn draw<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        frame: PauseFrame<'_>,
        gamepad_family: GamepadFamily,
        hint: HintSource,
    ) {
        let PauseFrame {
            settings,
            maps,
            menu_items,
            screen,
        } = frame;
        let res = screen.res;
        // One pixel more each way: the screen can end inside its last one.
        // The edge cuts off the rest.
        let d = &mut screen.begin(d);
        let past_edge = i32::from(screen.is_scaled());
        d.draw_rectangle(
            0,
            0,
            res.w as i32 + past_edge,
            res.h as i32 + past_edge,
            palette::engine_color(Pal::Black).alpha(0.8),
        );
        let border_padding = 4.0;
        d.draw_rectangle_lines_ex(
            Rectangle {
                x: border_padding,
                y: border_padding,
                width: res.w - border_padding * 2.0,
                height: res.h - border_padding * 2.0,
            },
            1.0,
            palette::engine_color(Pal::White),
        );

        let size = crate::font::MONOGRAM_SIZE as f32;
        let title = match self.view {
            View::Top => "PAUSED",
            View::SettingsMenu => "SETTINGS",
            View::InputMenu => "INPUT",
            View::InputTester => "INPUT TEST",
            View::KeyConfig => "KEYBOARD CONFIG",
            View::PadConfig => "GAMEPAD CONFIG",
            View::ConfirmClearSave => "CLEAR SAVE?",
        };
        let title_m = font.measure_text(title, size, 0.0);
        let title_x = ((res.w - title_m.x) * 0.5).round();
        d.draw_text_ex(
            font,
            title,
            Vector2::new(title_x, TITLE_Y),
            size,
            0.0,
            palette::engine_color(Pal::White),
        );

        let rows = Rows::of(self.view, menu_items.len());
        match (self.view, rows) {
            (View::Top, Some(rows)) => self.draw_top(d, font, menu_items, rows, res),
            (View::SettingsMenu, Some(rows)) => {
                self.draw_settings_menu(d, font, settings, rows, res)
            }
            (View::InputMenu, Some(rows)) => self.draw_input_menu(d, font, rows, res),
            (View::ConfirmClearSave, Some(rows)) => self.draw_confirm_clear(d, font, rows, screen),
            (View::InputTester, _) => {
                self.draw_input_tester(d, font, maps, gamepad_family, BODY_Y, res)
            }
            (View::KeyConfig, _) => self.draw_key_config(d, font, BODY_Y, res),
            (View::PadConfig, _) => self.draw_pad_config(d, font, gamepad_family, BODY_Y, res),
            (_, None) => {}
        }

        // Top view only, and only when the game is at least as tall as
        // the default resolution: on shorter games (e.g. 128x128) the
        // footer crowds the menu, so hide it.
        if self.view == View::Top && res.h >= crate::config::Resolution::DEFAULT.h {
            draw_hint_footer(d, font, maps, gamepad_family, hint, screen);
        }
    }
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self::new(ShownActions::default())
    }
}

/// Left-margin for vertical-list scenes. Proportional to the game
/// width so the menu reads at low resolutions (128x128 prototypes,
/// vertical games) without clipping into the indicator on the left or
/// running into the right edge with long labels. Clamped to a floor
/// so it doesn't crowd the indicator at extreme widths.
/// Which controls the hint footer names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintSource {
    /// The player's keyboard or gamepad bindings.
    Device(crate::input::InputSource),
    /// The touch overlay's BTN1 and BTN2, labeled "1" and "2" on screen.
    Touch,
    /// A finger on the rows, where the touch overlay lacks BTN1 or BTN2,
    /// or has the left touch stick in place of the d-pad.
    Tap,
}

/// Whether a finger made the most recent press, given the previous
/// answer and this frame's key/pad (`keys`) and touch presses. A finger
/// claims it, a key or pad press hands it back, and a frame with neither
/// keeps it. Android's Back is no key here.
fn touch_pressed_last(prev: bool, keys: &MenuInputs, touch: TouchPresses<'_>) -> bool {
    if touch.tap_y.is_some() || touch.overlay.pressed != 0 || touch.overlay.pause_pressed {
        true
    } else if keys.any() {
        false
    } else {
        prev
    }
}

/// Text for the Top view's confirm/back hint footer, labeled for the
/// player's current confirm (BTN1) and back (BTN2) controls.
fn hint_text(maps: Maps<'_>, family: GamepadFamily, hint: HintSource) -> Option<String> {
    use crate::input::{ACTION_BTN1, ACTION_BTN2, mapping_for};
    let (confirm, back) = match hint {
        HintSource::Tap => return Some("Tap a row to choose it".to_string()),
        HintSource::Touch => ("1", "2"),
        HintSource::Device(source) => (
            mapping_for(ACTION_BTN1, &maps.bindings, source, family)?,
            mapping_for(ACTION_BTN2, &maps.bindings, source, family)?,
        ),
    };
    Some(format!("Confirm: {confirm} • Back: {back}"))
}

/// The hint in lines that fit across `screen`. At one to one it always takes
/// one line, cut off in a narrow game.
fn hint_lines(hint: &str, screen: UiScreen, measure: impl Fn(&str) -> f32) -> Vec<&str> {
    let room = screen.res.w - item_x_for(screen.res) - 8.0;
    if screen.is_scaled() && measure(hint) > room {
        hint.split(" • ").collect()
    } else {
        vec![hint]
    }
}

/// Bottom-left footer showing the current confirm / back bindings.
fn draw_hint_footer<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    maps: Maps<'_>,
    family: GamepadFamily,
    source: HintSource,
    screen: UiScreen,
) {
    let Some(hint) = hint_text(maps, family, source) else {
        return;
    };
    let size = crate::font::MONOGRAM_SIZE as f32;
    let x = item_x_for(screen.res);
    let lines = hint_lines(&hint, screen, |text| font.measure_text(text, size, 0.0).x);
    for (i, line) in lines.iter().rev().enumerate() {
        let y = screen.res.h - size * (i + 1) as f32 - 10.0;
        d.draw_text_ex(
            font,
            line,
            Vector2::new(x, y),
            size,
            0.0,
            palette::engine_color(Pal::LightGray),
        );
    }
}

fn item_x_for(res: crate::config::Resolution) -> f32 {
    (res.w * 0.1).max(8.0).round()
}

/// Active-item indicator: a small white dot that oscillates next to
/// the selected row. Lives at the parent level because every list-
/// shaped scene uses it (Top, SettingsMenu, InputMenu,
/// ConfirmClearSave).
fn draw_indicator<D: RaylibDraw>(d: &mut D, time: f32, item_x: f32, center_y: f32) {
    let amplitude = 1.5_f32;
    let speed = 6.0_f32;
    let osc = (time * speed).sin() * amplitude;
    let cx = item_x - 8.0 + osc;
    d.draw_circle(
        cx as i32,
        center_y as i32,
        2.0,
        palette::engine_color(Pal::White),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Resolution;
    use crate::input::{
        ACTION_BTN1, ACTION_BTN2, ACTION_L1, ACTION_LEFT, ACTION_R1, ACTION_SELECT,
    };
    use crate::ui_scale::HIGH_RESOLUTIONS;
    use input_menu::INPUT_ITEM_TEST;
    use settings_menu::{SETTINGS_ITEM_FULLSCREEN, SETTINGS_ITEM_INPUT, SETTINGS_ITEM_MUSIC};
    use top::{item_clear, item_quit, item_reset, item_settings, top_count};

    // Convenience aliases: existing tests assume no menu items are
    // registered, so the named row constants resolve to their no-menu
    // positions. New tests that exercise menu items compute offsets
    // off the per-call menu_item count instead.
    fn item_settings_0() -> usize {
        item_settings(0)
    }
    fn item_clear_0() -> usize {
        item_clear(0)
    }
    fn item_reset_0() -> usize {
        item_reset(0)
    }
    #[cfg(desktop)]
    fn item_quit_0() -> usize {
        item_quit(0)
    }
    fn top_count_0() -> usize {
        top_count(0)
    }

    fn toggle() -> MenuInputs {
        MenuInputs {
            toggle: true,
            ..Default::default()
        }
    }

    fn down() -> MenuInputs {
        MenuInputs {
            down: true,
            ..Default::default()
        }
    }

    fn up() -> MenuInputs {
        MenuInputs {
            up: true,
            ..Default::default()
        }
    }

    fn btn1() -> MenuInputs {
        MenuInputs {
            btn1: true,
            ..Default::default()
        }
    }

    fn btn2() -> MenuInputs {
        MenuInputs {
            btn2: true,
            ..Default::default()
        }
    }

    fn left() -> MenuInputs {
        MenuInputs {
            left: true,
            ..Default::default()
        }
    }

    fn right() -> MenuInputs {
        MenuInputs {
            right: true,
            ..Default::default()
        }
    }

    /// Raw Backspace press.
    fn backspace_press() -> MenuInputs {
        MenuInputs {
            backspace: true,
            ..Default::default()
        }
    }

    /// Gamepad Start press. `read_inputs` folds Start into `toggle` so
    /// it climbs in views that don't override it, and also surfaces
    /// `start_press` so Pad Config can claim it as the reset gesture.
    fn start() -> MenuInputs {
        MenuInputs {
            toggle: true,
            start_press: true,
            ..Default::default()
        }
    }

    fn frame<'a>(
        s: &'a Settings,
        k: &'a Keymap,
        p: &'a PadMap,
        menu_items: &'a [String],
    ) -> PauseFrame<'a> {
        PauseFrame {
            settings: s,
            maps: Maps::new(k, p),
            menu_items,
            screen: UiScreen::of(Resolution::DEFAULT),
        }
    }

    fn step(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        inputs: MenuInputs,
    ) -> Option<PauseAction> {
        let p = PadMap::default();
        m.update_with(
            inputs,
            frame(s, k, &p, &[]),
            CaptureInputs::default(),
            0.016,
        )
    }

    fn step_with_pad(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        p: &PadMap,
        inputs: MenuInputs,
    ) -> Option<PauseAction> {
        m.update_with(inputs, frame(s, k, p, &[]), CaptureInputs::default(), 0.016)
    }

    fn step_with_menu_items(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        menu_items: &[String],
        inputs: MenuInputs,
    ) -> Option<PauseAction> {
        let p = PadMap::default();
        m.update_with(
            inputs,
            frame(s, k, &p, menu_items),
            CaptureInputs::default(),
            0.016,
        )
    }

    fn capture(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        key: KeyboardKey,
    ) -> Option<PauseAction> {
        let p = PadMap::default();
        let cap = CaptureInputs {
            kc: KeyConfigInputs {
                captured_key: Some(key),
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
    }

    fn capture_button(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        p: &PadMap,
        btn: GamepadButton,
    ) -> Option<PauseAction> {
        let cap = CaptureInputs {
            pc: PadConfigInputs {
                captured_button: Some(btn),
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
    }

    fn delete(m: &mut PauseMenu, s: &Settings, k: &Keymap) -> Option<PauseAction> {
        let p = PadMap::default();
        let cap = CaptureInputs {
            kc: KeyConfigInputs {
                delete: true,
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
    }

    fn pad_delete(m: &mut PauseMenu, s: &Settings, k: &Keymap, p: &PadMap) -> Option<PauseAction> {
        let cap = CaptureInputs {
            pc: PadConfigInputs {
                delete: true,
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
    }

    fn pad_backspace(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        p: &PadMap,
    ) -> Option<PauseAction> {
        let cap = CaptureInputs {
            pc: PadConfigInputs {
                undo: true,
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
    }

    fn backspace(m: &mut PauseMenu, s: &Settings, k: &Keymap) -> Option<PauseAction> {
        let p = PadMap::default();
        let cap = CaptureInputs {
            kc: KeyConfigInputs {
                backspace: true,
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
    }

    #[test]
    fn toggle_opens_and_closes_menu() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let action = step(&mut m, &s, &k, toggle());
        assert!(m.open);
        assert_eq!(m.view, View::Top);
        assert_eq!(action, None);
        let action = step(&mut m, &s, &k, toggle());
        assert!(!m.open);
        assert_eq!(action, Some(PauseAction::Resume));
    }

    /// The touch overlay's pause button is the menu toggle, like Esc.
    #[test]
    fn the_pause_button_opens_and_closes_menu() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let pause_button = MenuInputs::default().with_overlay(&OverlayPresses {
            pause_pressed: true,
            ..OverlayPresses::default()
        });
        let action = step(&mut m, &s, &k, pause_button);
        assert!(m.open);
        assert_eq!(action, None);
        let action = step(&mut m, &s, &k, pause_button);
        assert!(!m.open);
        assert_eq!(action, Some(PauseAction::Resume));
    }

    #[test]
    fn down_then_up_wraps_through_top_items() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        step(&mut m, &s, &k, up());
        assert_eq!(m.top_selected, top_count_0() - 1);
        step(&mut m, &s, &k, down());
        assert_eq!(m.top_selected, 0);
    }

    /// Helper: open the menu, walk to Settings, enter the Settings
    /// sub-menu, walk to the requested item, and stop there.
    fn enter_settings_at(m: &mut PauseMenu, s: &Settings, k: &Keymap, target: usize) {
        step(m, s, k, toggle());
        for _ in 0..item_settings_0() {
            step(m, s, k, down());
        }
        step(m, s, k, btn1());
        assert_eq!(m.view, View::SettingsMenu);
        for _ in 0..target {
            step(m, s, k, down());
        }
        assert_eq!(m.settings_menu_selected, target);
    }

    #[test]
    fn left_right_on_music_emits_set_music_volume() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_settings_at(&mut m, &s, &k, SETTINGS_ITEM_MUSIC);
        // Default is 1.0; right clamps at 1.0, left steps down to 0.8.
        // Both calls operate on the unchanged `Settings` because the
        // test never applies the emitted action.
        match step(&mut m, &s, &k, right()) {
            Some(PauseAction::SetMusicVolume(v)) => assert!((v - 1.0).abs() < 1e-5),
            other => panic!("expected SetMusicVolume, got {other:?}"),
        }
        match step(&mut m, &s, &k, left()) {
            Some(PauseAction::SetMusicVolume(v)) => assert!((v - 0.8).abs() < 1e-5),
            other => panic!("expected SetMusicVolume, got {other:?}"),
        }
    }

    #[test]
    fn left_right_on_fullscreen_emits_toggle() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_settings_at(&mut m, &s, &k, SETTINGS_ITEM_FULLSCREEN);
        assert_eq!(
            step(&mut m, &s, &k, right()),
            Some(PauseAction::ToggleFullscreen)
        );
        assert_eq!(
            step(&mut m, &s, &k, left()),
            Some(PauseAction::ToggleFullscreen)
        );
        assert_eq!(
            step(&mut m, &s, &k, btn1()),
            Some(PauseAction::ToggleFullscreen)
        );
    }

    #[test]
    fn confirm_clear_defaults_to_no_and_cancels_on_btn1() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_clear_0() {
            step(&mut m, &s, &k, down());
        }
        assert_eq!(m.top_selected, item_clear_0());
        assert_eq!(step(&mut m, &s, &k, btn1()), None);
        assert_eq!(m.view, View::ConfirmClearSave);
        assert_eq!(m.confirm_selected, 0);
        assert_eq!(step(&mut m, &s, &k, btn1()), None);
        assert_eq!(m.view, View::Top);
    }

    #[test]
    fn confirm_clear_yes_emits_clear_save() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_clear_0() {
            step(&mut m, &s, &k, down());
        }
        step(&mut m, &s, &k, btn1());
        step(&mut m, &s, &k, down());
        assert_eq!(m.confirm_selected, 1);
        assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::ClearSave));
        assert_eq!(m.view, View::Top);
    }

    #[test]
    fn btn2_in_confirm_returns_to_top() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_clear_0() {
            step(&mut m, &s, &k, down());
        }
        step(&mut m, &s, &k, btn1());
        assert_eq!(m.view, View::ConfirmClearSave);
        assert_eq!(step(&mut m, &s, &k, btn2()), None);
        assert_eq!(m.view, View::Top);
    }

    /// Helper: open the menu and land in InputMenu (Top -> Settings ->
    /// Input -> InputMenu).
    fn enter_input_menu(m: &mut PauseMenu, s: &Settings, k: &Keymap) {
        enter_settings_at(m, s, k, SETTINGS_ITEM_INPUT);
        step(m, s, k, btn1());
        assert_eq!(m.view, View::InputMenu);
    }

    #[test]
    fn input_lands_on_input_menu_and_btn2_returns_to_settings() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_input_menu(&mut m, &s, &k);
        // Default selection is Test Input.
        assert_eq!(m.input_menu_selected, INPUT_ITEM_TEST);
        step(&mut m, &s, &k, btn2());
        assert_eq!(m.view, View::SettingsMenu);
    }

    #[test]
    fn input_menu_test_enters_tester_and_buttons_are_not_consumed() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_input_menu(&mut m, &s, &k);
        step(&mut m, &s, &k, btn1()); // InputMenu -> InputTester (Test selected)
        assert_eq!(m.view, View::InputTester);
        // Inside the tester, BTN1/BTN2 should NOT change view: they
        // are testable inputs. Only toggle (Esc/P/Start) exits.
        step(&mut m, &s, &k, btn1());
        assert_eq!(m.view, View::InputTester);
        step(&mut m, &s, &k, btn2());
        assert_eq!(m.view, View::InputTester);
        // Toggle returns to InputMenu (one level up), not all the way
        // out of the menu.
        let action = step(&mut m, &s, &k, toggle());
        assert_eq!(action, None);
        assert_eq!(m.view, View::InputMenu);
        assert!(m.open);
    }

    #[test]
    fn reset_and_quit_emit_their_actions() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_reset_0() {
            step(&mut m, &s, &k, down());
        }
        assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::ResetGame));
        assert!(!m.open, "Reset Game should close the menu");

        step(&mut m, &s, &k, toggle());
        for _ in 0..item_quit_0() {
            step(&mut m, &s, &k, down());
        }
        assert_eq!(m.top_selected, item_quit_0());
        assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::Quit));
    }

    #[test]
    fn toggle_climbs_one_level() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_input_menu(&mut m, &s, &k);
        // Toggle from InputMenu returns to SettingsMenu.
        let action = step(&mut m, &s, &k, toggle());
        assert_eq!(action, None);
        assert_eq!(m.view, View::SettingsMenu);
        // From SettingsMenu, toggle returns to Top.
        let action = step(&mut m, &s, &k, toggle());
        assert_eq!(action, None);
        assert_eq!(m.view, View::Top);
        // Toggle from Top closes the whole menu.
        let action = step(&mut m, &s, &k, toggle());
        assert!(!m.open);
        assert_eq!(action, Some(PauseAction::Resume));
    }

    fn open_to_key_config(m: &mut PauseMenu, s: &Settings, k: &Keymap) {
        enter_input_menu(m, s, k);
        // InputMenu: select "Configure Keys" (item 1) and confirm.
        step(m, s, k, down());
        step(m, s, k, btn1());
    }

    #[test]
    fn entering_key_config_seeds_staging_from_current_keymap() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let mut k = Keymap::default();
        k.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
        open_to_key_config(&mut m, &s, &k);
        assert_eq!(m.view, View::KeyConfig);
        let state = m.key_config.as_ref().expect("key_config initialized");
        assert_eq!(state.action_index, 0);
        assert_eq!(
            state.staging.overrides[ACTION_LEFT as usize - 1],
            Some(KeyboardKey::KEY_W)
        );
    }

    /// The arrows navigate the menu, but in Key Config they're keys to
    /// bind like any other: capturing Up binds it and moves nothing.
    #[test]
    fn key_config_binds_an_arrow_instead_of_navigating() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_key_config(&mut m, &s, &k);
        let cap = CaptureInputs {
            kc: KeyConfigInputs {
                captured_key: Some(KeyboardKey::KEY_UP),
                ..Default::default()
            },
            ..Default::default()
        };
        let up = MenuInputs {
            up: true,
            ..MenuInputs::default()
        };
        assert_eq!(m.update_with(up, frame(&s, &k, &p, &[]), cap, 0.016), None);
        assert_eq!(m.view, View::KeyConfig);
        let state = m.key_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(
            state.staging.overrides[ACTION_LEFT as usize - 1],
            Some(KeyboardKey::KEY_UP)
        );
    }

    #[test]
    fn capturing_a_key_for_every_action_emits_set_keymap_and_returns_to_tester() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);

        use KeyboardKey::*;
        // LEFT RIGHT UP DOWN, BTN1–BTN4, L1 L2 R1 R2, SELECT.
        let captures = [
            KEY_A, KEY_D, KEY_W, KEY_S, KEY_J, KEY_K, KEY_L, KEY_H, KEY_Q, KEY_ONE, KEY_E,
            KEY_THREE, KEY_SPACE,
        ];
        let (last, rest) = captures.split_last().unwrap();
        for key in rest {
            assert_eq!(capture(&mut m, &s, &k, *key), None);
        }
        let final_action = capture(&mut m, &s, &k, *last);
        match final_action {
            Some(PauseAction::SetKeymap(km)) => {
                for (i, key) in captures.iter().enumerate() {
                    assert_eq!(km.overrides[i], Some(*key));
                }
            }
            other => panic!("expected SetKeymap, got {other:?}"),
        }
        assert_eq!(m.view, View::InputTester);
        assert!(m.key_config.is_none());
    }

    #[test]
    fn toggle_during_key_config_cancels_capture_only() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);
        capture(&mut m, &s, &k, KeyboardKey::KEY_W);
        let action = step(&mut m, &s, &k, toggle());
        assert_eq!(action, None, "toggle in KeyConfig should not emit anything");
        // Cancel returns to the parent InputMenu, not the Tester:
        // toggle is "go up one level" everywhere.
        assert_eq!(m.view, View::InputMenu);
        assert!(m.key_config.is_none());
        assert!(m.open, "menu stays open; only the capture was abandoned");
    }

    #[test]
    fn duplicate_key_press_is_rejected_and_keeps_player_on_current_action() {
        // Mashing the same key shouldn't silently advance: previous
        // capture wins, the duplicate press is a no-op, and the
        // active action stays put until the player picks another key.
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);
        // First W: assigned to LEFT, advance to RIGHT.
        capture(&mut m, &s, &k, KeyboardKey::KEY_W);
        let state = m.key_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(state.staging.overrides[0], Some(KeyboardKey::KEY_W));
        // Second W on RIGHT: rejected. Stay on RIGHT, slot 1 untouched.
        let action = capture(&mut m, &s, &k, KeyboardKey::KEY_W);
        assert_eq!(action, None);
        let state = m.key_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(state.staging.overrides[1], None);
    }

    #[test]
    fn backspace_undoes_last_capture_and_steps_back_one_action() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);
        capture(&mut m, &s, &k, KeyboardKey::KEY_A);
        capture(&mut m, &s, &k, KeyboardKey::KEY_D);
        // Backspace from RIGHT->UP transition: undo D, return to RIGHT.
        let action = backspace(&mut m, &s, &k);
        assert_eq!(action, None);
        let state = m.key_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(state.staging.overrides[0], Some(KeyboardKey::KEY_A));
        assert_eq!(state.staging.overrides[1], None);
    }

    #[test]
    fn backspace_at_first_action_is_a_noop() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);
        let action = backspace(&mut m, &s, &k);
        assert_eq!(action, None);
        let state = m.key_config.as_ref().unwrap();
        assert_eq!(state.action_index, 0);
        assert!(state.staging.overrides.iter().all(|s| s.is_none()));
    }

    #[test]
    fn delete_during_key_config_emits_default_keymap() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let mut k = Keymap::default();
        k.overrides[0] = Some(KeyboardKey::KEY_W);
        open_to_key_config(&mut m, &s, &k);
        // Stage a partial capture, then DEL: result is full reset, not
        // the partial staging.
        capture(&mut m, &s, &k, KeyboardKey::KEY_A);
        match delete(&mut m, &s, &k) {
            Some(PauseAction::SetKeymap(km)) => {
                assert_eq!(km, Keymap::default());
            }
            other => panic!("expected SetKeymap(default), got {other:?}"),
        }
        assert_eq!(m.view, View::InputTester);
        assert!(m.key_config.is_none());
    }

    #[test]
    fn a_capture_knows_nothing_of_the_games_defaults() {
        use crate::bindings::{DefaultBindings, LayeredBindings};
        use KeyboardKey::*;
        let mut game = DefaultBindings::default();
        game.keys[ACTION_BTN1 as usize - 1] = Some(KEY_I);
        let mut bindings = LayeredBindings::new(game, Keymap::default(), PadMap::default());
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let mut go = |bindings: &LayeredBindings, inputs, kc| {
            let frame = PauseFrame {
                settings: &s,
                maps: Maps::of(bindings),
                menu_items: &[],
                screen: UiScreen::of(Resolution::DEFAULT),
            };
            let cap = CaptureInputs {
                kc,
                ..Default::default()
            };
            m.update_with(inputs, frame, cap, 0.016)
        };
        let none = KeyConfigInputs::default;
        go(&bindings, toggle(), none());
        for _ in 0..item_settings_0() {
            go(&bindings, down(), none());
        }
        go(&bindings, btn1(), none());
        for _ in 0..SETTINGS_ITEM_INPUT {
            go(&bindings, down(), none());
        }
        for input in [btn1(), down(), btn1()] {
            go(&bindings, input, none());
        }

        // LEFT takes the game's own key for BTN1, and BTN1 another.
        let pressed = [
            KEY_I, KEY_D, KEY_W, KEY_S, KEY_X, KEY_K, KEY_L, KEY_H, KEY_Q, KEY_ONE, KEY_E,
            KEY_THREE, KEY_SPACE,
        ];
        let mut emitted = Vec::new();
        for key in pressed {
            let kc = KeyConfigInputs {
                captured_key: Some(key),
                ..Default::default()
            };
            emitted.extend(go(&bindings, MenuInputs::default(), kc));
        }
        let [PauseAction::SetKeymap(remaps)] = &emitted[..] else {
            panic!("expected one SetKeymap, got {emitted:?}");
        };
        assert_eq!(remaps.overrides, pressed.map(Some));
        bindings.set_keymap(remaps.clone());
        assert_eq!(bindings.resolved().key(ACTION_LEFT), Some(KEY_I));
        assert_eq!(bindings.resolved().key(ACTION_BTN1), Some(KEY_X));
    }

    /// Configure Gamepad starts from the remaps, not from the bindings in
    /// force, and both of its resets return to the game's defaults.
    #[test]
    fn the_gamepad_capture_ignores_the_games_defaults_and_resets_to_them() {
        use crate::bindings::{DefaultBindings, LayeredBindings, per_action};
        use GamepadButton::*;
        let game = DefaultBindings {
            buttons: per_action(&[(ACTION_BTN1, GAMEPAD_BUTTON_RIGHT_FACE_UP)]),
            ..DefaultBindings::default()
        };
        let s = Settings::default();
        let remapped = PadMap {
            overrides: per_action(&[(ACTION_BTN2, GAMEPAD_BUTTON_LEFT_TRIGGER_1)]),
        };
        let delete = PadConfigInputs {
            delete: true,
            ..Default::default()
        };
        for (inputs, pc) in [
            (MenuInputs::default(), delete),
            (start(), PadConfigInputs::default()),
        ] {
            let mut bindings =
                LayeredBindings::new(game.clone(), Keymap::default(), remapped.clone());
            let mut m = PauseMenu::default();
            let k = Keymap::default();
            open_to_pad_config(&mut m, &s, &k, bindings.pad_map());
            m.view = View::InputMenu;
            let frame = PauseFrame {
                settings: &s,
                maps: Maps::of(&bindings),
                menu_items: &[],
                screen: UiScreen::of(Resolution::DEFAULT),
            };
            m.update_with(btn1(), frame, CaptureInputs::default(), 0.016);
            assert_eq!(m.view, View::PadConfig);
            assert_eq!(m.pad_config.as_ref().unwrap().staging, remapped);

            let cap = CaptureInputs {
                pc,
                ..Default::default()
            };
            let Some(PauseAction::SetGamepadMap(emptied)) =
                m.update_with(inputs, frame, cap, 0.016)
            else {
                panic!("the reset emits a pad map");
            };
            bindings.set_pad_map(emptied);
            assert_eq!(bindings.pad_map(), &PadMap::default());
            let button = |action| bindings.resolved().button(action, GamepadFamily::Xbox);
            assert_eq!(button(ACTION_BTN1), Some(GAMEPAD_BUTTON_RIGHT_FACE_UP));
            assert_eq!(button(ACTION_BTN2), Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT));
        }
    }

    fn open_to_pad_config(m: &mut PauseMenu, s: &Settings, k: &Keymap, p: &PadMap) {
        // Top -> Settings -> Input -> InputMenu (Test selected by default).
        step_with_pad(m, s, k, p, toggle());
        for _ in 0..item_settings_0() {
            step_with_pad(m, s, k, p, down());
        }
        step_with_pad(m, s, k, p, btn1());
        for _ in 0..SETTINGS_ITEM_INPUT {
            step_with_pad(m, s, k, p, down());
        }
        step_with_pad(m, s, k, p, btn1());
        // InputMenu: down twice to reach "Configure Gamepad", confirm.
        step_with_pad(m, s, k, p, down());
        step_with_pad(m, s, k, p, down());
        step_with_pad(m, s, k, p, btn1());
    }

    #[test]
    fn entering_pad_config_seeds_staging_from_current_pad_map() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let mut p = PadMap::default();
        p.overrides[ACTION_BTN1 as usize - 1] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1);
        open_to_pad_config(&mut m, &s, &k, &p);
        assert_eq!(m.view, View::PadConfig);
        let state = m.pad_config.as_ref().expect("pad_config initialized");
        assert_eq!(state.action_index, 0);
        assert_eq!(
            state.staging.overrides[ACTION_BTN1 as usize - 1],
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1)
        );
    }

    #[test]
    fn capturing_a_button_for_every_action_emits_set_gamepad_map_and_returns_to_tester() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_pad_config(&mut m, &s, &k, &p);

        use GamepadButton::*;
        // LEFT RIGHT UP DOWN, BTN1–BTN4, L1 L2 R1 R2, SELECT. Select is
        // a binding here, not the undo gesture.
        let captures = [
            GAMEPAD_BUTTON_LEFT_FACE_LEFT,
            GAMEPAD_BUTTON_LEFT_FACE_RIGHT,
            GAMEPAD_BUTTON_LEFT_FACE_UP,
            GAMEPAD_BUTTON_LEFT_FACE_DOWN,
            GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
            GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
            GAMEPAD_BUTTON_RIGHT_FACE_UP,
            GAMEPAD_BUTTON_LEFT_TRIGGER_1,
            GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
            GAMEPAD_BUTTON_LEFT_TRIGGER_2,
            GAMEPAD_BUTTON_MIDDLE_LEFT,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
        ];
        let (last, rest) = captures.split_last().unwrap();
        for btn in rest {
            assert_eq!(capture_button(&mut m, &s, &k, &p, *btn), None);
        }
        let final_action = capture_button(&mut m, &s, &k, &p, *last);
        match final_action {
            Some(PauseAction::SetGamepadMap(pm)) => {
                for (i, btn) in captures.iter().enumerate() {
                    assert_eq!(pm.overrides[i], Some(*btn));
                }
            }
            other => panic!("expected SetGamepadMap, got {other:?}"),
        }
        assert_eq!(m.view, View::InputTester);
        assert!(m.pad_config.is_none());
    }

    #[test]
    fn duplicate_button_press_during_pad_config_is_rejected() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_pad_config(&mut m, &s, &k, &p);
        // First face-down: bound to BTN1, advance to BTN2.
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        let state = m.pad_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(
            state.staging.overrides[0],
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
        // Second face-down on BTN2: rejected. Stay on BTN2, slot 1
        // untouched.
        let action = capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        assert_eq!(action, None);
        let state = m.pad_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(state.staging.overrides[1], None);
    }

    #[test]
    fn pad_backspace_undoes_last_capture() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_pad_config(&mut m, &s, &k, &p);
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
        );
        // Undo: clear slot 1, return to BTN2.
        assert_eq!(pad_backspace(&mut m, &s, &k, &p), None);
        let state = m.pad_config.as_ref().unwrap();
        assert_eq!(state.action_index, 1);
        assert_eq!(
            state.staging.overrides[0],
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
        assert_eq!(state.staging.overrides[1], None);
    }

    #[test]
    fn pad_delete_emits_default_gamepad_map() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let mut p = PadMap::default();
        p.overrides[ACTION_BTN1 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
        open_to_pad_config(&mut m, &s, &k, &p);
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        match pad_delete(&mut m, &s, &k, &p) {
            Some(PauseAction::SetGamepadMap(pm)) => {
                assert_eq!(pm, PadMap::default());
            }
            other => panic!("expected SetGamepadMap(default), got {other:?}"),
        }
        assert_eq!(m.view, View::InputTester);
        assert!(m.pad_config.is_none());
    }

    #[test]
    fn toggle_during_pad_config_cancels_capture_only() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_pad_config(&mut m, &s, &k, &p);
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        let action = step_with_pad(&mut m, &s, &k, &p, toggle());
        assert_eq!(action, None);
        assert_eq!(m.view, View::InputMenu);
        assert!(m.pad_config.is_none());
        assert!(m.open);
    }

    /// Reaching PadConfig from the Tester requires the third menu
    /// item. Guards against off-by-one if more items are added later.
    #[test]
    fn pad_config_is_the_third_input_menu_item() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        // Open + walk through Settings -> Input -> InputMenu, then
        // down twice to land on INPUT_ITEM_CONFIGURE_PAD.
        step_with_pad(&mut m, &s, &k, &p, toggle());
        for _ in 0..item_settings_0() {
            step_with_pad(&mut m, &s, &k, &p, down());
        }
        step_with_pad(&mut m, &s, &k, &p, btn1());
        for _ in 0..SETTINGS_ITEM_INPUT {
            step_with_pad(&mut m, &s, &k, &p, down());
        }
        step_with_pad(&mut m, &s, &k, &p, btn1());
        step_with_pad(&mut m, &s, &k, &p, down());
        step_with_pad(&mut m, &s, &k, &p, down());
        assert_eq!(m.input_menu_selected, input_menu::INPUT_ITEM_CONFIGURE_PAD,);
        step_with_pad(&mut m, &s, &k, &p, btn1());
        assert_eq!(m.view, View::PadConfig);
    }

    #[test]
    fn start_during_pad_config_resets_and_drops_to_tester() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let mut p = PadMap::default();
        p.overrides[ACTION_BTN1 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
        open_to_pad_config(&mut m, &s, &k, &p);
        // Stage a partial capture, then gamepad Start: result is full
        // reset (the gamepad-side counterpart to keyboard DEL).
        capture_button(
            &mut m,
            &s,
            &k,
            &p,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        );
        match step_with_pad(&mut m, &s, &k, &p, start()) {
            Some(PauseAction::SetGamepadMap(pm)) => {
                assert_eq!(pm, PadMap::default());
            }
            other => panic!("expected SetGamepadMap(default), got {other:?}"),
        }
        assert_eq!(m.view, View::InputTester);
        assert!(m.pad_config.is_none());
    }

    /// Esc (or P) in PadConfig still cancels without resetting: only
    /// the gamepad's Start triggers the destructive reset gesture.
    /// `toggle()` here simulates Esc since it sets `toggle: true`
    /// without `start_press`.
    #[test]
    fn esc_in_pad_config_climbs_one_level_without_resetting() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let mut p = PadMap::default();
        p.overrides[ACTION_BTN1 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
        open_to_pad_config(&mut m, &s, &k, &p);
        let action = step_with_pad(&mut m, &s, &k, &p, toggle());
        assert_eq!(action, None, "Esc must not emit a destructive reset");
        assert_eq!(m.view, View::InputMenu);
        assert!(m.pad_config.is_none());
    }

    /// Sanity-check that Start in every non-PadConfig view still climbs
    /// one level (matching today's behavior). Only PadConfig overrides
    /// the gamepad Start.
    #[test]
    fn start_in_non_pad_views_keeps_climb_semantics() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        // From Top: Start closes the menu.
        step_with_pad(&mut m, &s, &k, &p, toggle());
        assert_eq!(
            step_with_pad(&mut m, &s, &k, &p, start()),
            Some(PauseAction::Resume),
        );
        assert!(!m.open);

        // From SettingsMenu: Start climbs to Top (one level).
        step_with_pad(&mut m, &s, &k, &p, toggle());
        for _ in 0..item_settings_0() {
            step_with_pad(&mut m, &s, &k, &p, down());
        }
        step_with_pad(&mut m, &s, &k, &p, btn1());
        assert_eq!(m.view, View::SettingsMenu);
        assert_eq!(step_with_pad(&mut m, &s, &k, &p, start()), None);
        assert_eq!(m.view, View::Top);
    }

    /// The keymap a finished Configure Keys emitted.
    fn set_keymap(action: Option<PauseAction>) -> Keymap {
        match action {
            Some(PauseAction::SetKeymap(keymap)) => keymap,
            other => panic!("expected SetKeymap, got {other:?}"),
        }
    }

    #[test]
    fn configure_keys_asks_only_for_the_actions_the_game_named() {
        use crate::bindings::per_action;
        use KeyboardKey::*;
        let mut m = PauseMenu::new(ShownActions::named(r#"L1 = "Left arm", R1 = "Right arm""#));
        let s = Settings::default();
        // A hidden action's remap survives a capture that leaves its key.
        let k = Keymap {
            overrides: per_action(&[(ACTION_LEFT, KEY_Z)]),
        };
        open_to_key_config(&mut m, &s, &k);
        for key in [KEY_A, KEY_B, KEY_C] {
            assert_eq!(capture(&mut m, &s, &k, key), None);
        }
        let emitted = set_keymap(capture(&mut m, &s, &k, KEY_D));
        assert_eq!(
            emitted.overrides,
            per_action(&[
                (ACTION_LEFT, KEY_Z),
                (ACTION_BTN1, KEY_A),
                (ACTION_BTN2, KEY_B),
                (ACTION_L1, KEY_C),
                (ACTION_R1, KEY_D),
            ])
        );
        assert_eq!(m.view, View::InputTester);
    }

    #[test]
    fn configure_gamepad_asks_only_for_the_actions_the_game_named() {
        use crate::bindings::per_action;
        use GamepadButton::*;
        let mut m = PauseMenu::new(ShownActions::named(r#"L1 = "Left arm""#));
        let s = Settings::default();
        let k = Keymap::default();
        // The hidden action's button is free to take.
        let p = PadMap {
            overrides: per_action(&[(ACTION_LEFT, GAMEPAD_BUTTON_LEFT_TRIGGER_1)]),
        };
        open_to_pad_config(&mut m, &s, &k, &p);
        let (south, east, l1) = (
            GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
            GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
            GAMEPAD_BUTTON_LEFT_TRIGGER_1,
        );
        assert_eq!(capture_button(&mut m, &s, &k, &p, south), None);
        assert_eq!(capture_button(&mut m, &s, &k, &p, east), None);
        assert_eq!(pad_backspace(&mut m, &s, &k, &p), None);
        assert_eq!(capture_button(&mut m, &s, &k, &p, east), None);
        assert_eq!(
            capture_button(&mut m, &s, &k, &p, l1),
            Some(PauseAction::SetGamepadMap(PadMap {
                overrides: per_action(&[
                    (ACTION_BTN1, south),
                    (ACTION_BTN2, east),
                    (ACTION_L1, l1)
                ]),
            }))
        );
    }

    #[test]
    fn undo_steps_back_over_hidden_actions() {
        use crate::bindings::per_action;
        use KeyboardKey::*;
        // LEFT, BTN1, BTN2 and SELECT show, with gaps between them.
        let mut m = PauseMenu::new(ShownActions::named(r#"LEFT = "Walk", SELECT = "Map""#));
        let s = Settings::default();
        let k = Keymap {
            overrides: per_action(&[(ACTION_L1, KEY_Z)]),
        };
        open_to_key_config(&mut m, &s, &k);
        for key in [KEY_A, KEY_B, KEY_C] {
            capture(&mut m, &s, &k, key);
        }
        for _ in 0..5 {
            assert_eq!(backspace(&mut m, &s, &k), None);
        }
        for key in [KEY_D, KEY_E, KEY_F] {
            assert_eq!(capture(&mut m, &s, &k, key), None);
        }
        let emitted = set_keymap(capture(&mut m, &s, &k, KEY_G));
        assert_eq!(
            emitted.overrides,
            per_action(&[
                (ACTION_LEFT, KEY_D),
                (ACTION_BTN1, KEY_E),
                (ACTION_BTN2, KEY_F),
                (ACTION_L1, KEY_Z),
                (ACTION_SELECT, KEY_G),
            ])
        );
    }

    #[test]
    fn a_hidden_actions_remap_gives_up_its_key_only_to_a_finished_capture() {
        use crate::bindings::per_action;
        use KeyboardKey::*;
        let s = Settings::default();
        let k = Keymap {
            overrides: per_action(&[(ACTION_L1, KEY_Z), (ACTION_BTN2, KEY_X)]),
        };

        // Z is the hidden L1's, X the shown BTN2's.
        let mut m = PauseMenu::new(ShownActions::named(""));
        open_to_key_config(&mut m, &s, &k);
        assert_eq!(capture(&mut m, &s, &k, KEY_X), None);
        assert_eq!(capture(&mut m, &s, &k, KEY_Z), None);
        let emitted = set_keymap(capture(&mut m, &s, &k, KEY_X));
        assert_eq!(
            emitted.overrides,
            per_action(&[(ACTION_BTN1, KEY_Z), (ACTION_BTN2, KEY_X)])
        );

        // Undone, the key goes back to the hidden action.
        let mut m = PauseMenu::new(ShownActions::named(""));
        open_to_key_config(&mut m, &s, &k);
        capture(&mut m, &s, &k, KEY_Z);
        backspace(&mut m, &s, &k);
        capture(&mut m, &s, &k, KEY_A);
        let emitted = set_keymap(capture(&mut m, &s, &k, KEY_B));
        assert_eq!(emitted.overrides[ACTION_L1 as usize - 1], Some(KEY_Z));
    }

    fn btn1_top_at(
        m: &mut PauseMenu,
        s: &Settings,
        k: &Keymap,
        menu_items: &[String],
        row: usize,
    ) -> Option<PauseAction> {
        // Open the menu, walk to `row` in Top, and press BTN1.
        step_with_menu_items(m, s, k, menu_items, toggle());
        for _ in 0..row {
            step_with_menu_items(m, s, k, menu_items, down());
        }
        assert_eq!(m.top_selected, row);
        step_with_menu_items(m, s, k, menu_items, btn1())
    }

    #[test]
    fn registered_menu_item_sits_between_continue_and_settings() {
        // With one registered item, Continue is row 0, the menu item is
        // row 1, and Settings shifts to row 2.
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let items = vec!["Title Screen".to_string()];

        // BTN1 at row 1 fires the menu item, doesn't open Settings.
        assert_eq!(
            btn1_top_at(&mut m, &s, &k, &items, 1),
            Some(PauseAction::FireMenuItem(0)),
        );
        // Menu stays open (the session is the one that toggles open on
        // FireMenuItem; the pure transition doesn't auto-close).
        assert!(m.open);
        assert_eq!(m.view, View::Top);

        // BTN1 at row 2 still lands on Settings (shifted by 1).
        let mut m = PauseMenu::default();
        assert_eq!(btn1_top_at(&mut m, &s, &k, &items, 2), None);
        assert_eq!(m.view, View::SettingsMenu);
    }

    #[test]
    fn multiple_registered_items_fire_with_correct_indices() {
        let s = Settings::default();
        let k = Keymap::default();
        let items = vec![
            "Title Screen".to_string(),
            "Skip Level".to_string(),
            "Restart Run".to_string(),
        ];

        // Three items: rows 1, 2, 3.
        for (row, expected_idx) in [(1, 0), (2, 1), (3, 2)] {
            let mut m = PauseMenu::default();
            assert_eq!(
                btn1_top_at(&mut m, &s, &k, &items, row),
                Some(PauseAction::FireMenuItem(expected_idx)),
            );
        }
    }

    #[test]
    fn menu_opened_without_item_labels_still_fires_items_once_open() {
        // The session only snapshots menu item labels while the menu is
        // open, so the frame that opens it passes none. The items must
        // still be reachable on the following frames.
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let items = vec!["Title Screen".to_string()];

        step_with_menu_items(&mut m, &s, &k, &[], toggle());
        assert!(m.open);
        step_with_menu_items(&mut m, &s, &k, &items, down());
        assert_eq!(
            step_with_menu_items(&mut m, &s, &k, &items, btn1()),
            Some(PauseAction::FireMenuItem(0)),
        );
    }

    #[test]
    fn top_row_count_grows_with_registered_items() {
        // Wrap-around respects the new row count, so down() from the
        // last static row wraps to Continue past the menu items.
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let items = vec!["A".to_string(), "B".to_string()];

        step_with_menu_items(&mut m, &s, &k, &items, toggle());
        // up() from Continue wraps to the last row (Quit on native).
        step_with_menu_items(&mut m, &s, &k, &items, up());
        let expected_last = top::top_count(items.len()) - 1;
        assert_eq!(m.top_selected, expected_last);
        // down() wraps back to Continue.
        step_with_menu_items(&mut m, &s, &k, &items, down());
        assert_eq!(m.top_selected, 0);
    }

    #[test]
    fn hint_footer_labels_follow_remapped_confirm_and_back() {
        use crate::input::InputSource;
        let mut k = Keymap::default();
        let mut p = PadMap::default();
        let xbox = GamepadFamily::Xbox;
        let maps = Maps::new(&k, &p);
        assert_eq!(
            hint_text(maps, xbox, HintSource::Device(InputSource::Gamepad)).as_deref(),
            Some("Confirm: A • Back: B"),
        );
        assert_eq!(
            hint_text(maps, xbox, HintSource::Device(InputSource::Keyboard)).as_deref(),
            Some("Confirm: J • Back: K"),
        );

        k.overrides[crate::input::ACTION_BTN1 as usize - 1] = Some(KeyboardKey::KEY_U);
        k.overrides[crate::input::ACTION_BTN2 as usize - 1] = Some(KeyboardKey::KEY_I);
        p.overrides[ACTION_BTN1 as usize - 1] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP);
        p.overrides[ACTION_BTN2 as usize - 1] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT);
        let maps = Maps::new(&k, &p);
        assert_eq!(
            hint_text(maps, xbox, HintSource::Device(InputSource::Keyboard)).as_deref(),
            Some("Confirm: U • Back: I"),
        );
        assert_eq!(
            hint_text(maps, xbox, HintSource::Device(InputSource::Gamepad)).as_deref(),
            Some("Confirm: Y • Back: X"),
        );
        assert_eq!(
            hint_text(
                maps,
                GamepadFamily::PlayStation,
                HintSource::Device(InputSource::Gamepad)
            )
            .as_deref(),
            Some("Confirm: Triangle • Back: Square"),
        );
    }

    #[test]
    fn hint_footer_names_the_overlay_buttons_for_touch_players() {
        let k = Keymap::default();
        let p = PadMap::default();
        let maps = Maps::new(&k, &p);
        assert_eq!(
            hint_text(maps, GamepadFamily::Xbox, HintSource::Touch).as_deref(),
            Some("Confirm: 1 • Back: 2"),
        );
        assert_eq!(
            hint_text(maps, GamepadFamily::Xbox, HintSource::Tap).as_deref(),
            Some("Tap a row to choose it"),
        );
    }

    #[test]
    fn the_hint_follows_whichever_device_pressed_last() {
        let quiet = MenuInputs::default();
        let key = MenuInputs {
            down: true,
            ..MenuInputs::default()
        };
        let none = OverlayPresses::default();
        let tap = OverlayPresses {
            pressed: crate::input::action_bit(crate::input::ACTION_BTN1),
            ..OverlayPresses::default()
        };
        let pause_tap = OverlayPresses {
            pause_pressed: true,
            ..OverlayPresses::default()
        };
        let hold = OverlayPresses {
            held: crate::input::action_bit(crate::input::ACTION_BTN1),
            ..OverlayPresses::default()
        };

        fn on_overlay(overlay: &OverlayPresses) -> TouchPresses<'_> {
            TouchPresses {
                overlay,
                tap_y: None,
            }
        }
        let on_a_row = TouchPresses {
            overlay: &none,
            tap_y: Some(50.0),
        };

        assert!(touch_pressed_last(false, &quiet, on_a_row));
        assert!(touch_pressed_last(false, &quiet, on_overlay(&tap)));
        assert!(touch_pressed_last(false, &quiet, on_overlay(&pause_tap)));
        // Nothing new pressed: keep whatever was last.
        assert!(touch_pressed_last(true, &quiet, on_overlay(&none)));
        assert!(touch_pressed_last(true, &quiet, on_overlay(&hold)));
        assert!(!touch_pressed_last(false, &quiet, on_overlay(&hold)));
        // Android's Back says nothing about keys.
        assert!(touch_pressed_last(true, &system_back(), on_overlay(&none)));
        // A key or pad press hands the hint back.
        assert!(!touch_pressed_last(true, &key, on_overlay(&none)));
        assert!(!touch_pressed_last(true, &key, on_overlay(&hold)));
    }

    /// Android's Back button or gesture.
    fn system_back() -> MenuInputs {
        MenuInputs {
            system_back: true,
            ..Default::default()
        }
    }

    /// A finger landing in the middle of row `i` of the view that `m` shows.
    fn tap_row(m: &PauseMenu, i: usize) -> MenuInputs {
        MenuInputs {
            tap_y: Some(Rows::of(m.view, 0).unwrap().y(i) + 8.0),
            ..Default::default()
        }
    }

    #[test]
    fn androids_back_opens_the_menu_and_backs_out_one_level_in_every_view() {
        let s = Settings::default();
        let k = Keymap::default();
        for (view, parent) in [
            (View::SettingsMenu, View::Top),
            (View::InputMenu, View::SettingsMenu),
            (View::InputTester, View::InputMenu),
            (View::KeyConfig, View::InputMenu),
            (View::PadConfig, View::InputMenu),
            (View::ConfirmClearSave, View::Top),
        ] {
            let mut m = PauseMenu::default();
            step(&mut m, &s, &k, system_back());
            assert!(m.open);
            m.view = view;
            assert_eq!(step(&mut m, &s, &k, system_back()), None);
            assert_eq!(m.view, parent, "from {view:?}");
        }
        let mut m = PauseMenu::default();
        step(&mut m, &s, &k, system_back());
        assert_eq!(
            step(&mut m, &s, &k, system_back()),
            Some(PauseAction::Resume)
        );
        assert!(!m.open);
    }

    #[test]
    fn a_tap_chooses_the_row_under_it() {
        let s = Settings::default();
        let k = Keymap::default();
        let mut m = PauseMenu::default();
        // A tap doesn't open the menu.
        let tap = MenuInputs {
            tap_y: Some(50.0),
            ..Default::default()
        };
        step(&mut m, &s, &k, tap);
        assert!(!m.open);

        step(&mut m, &s, &k, toggle());
        let tap = tap_row(&m, item_settings_0());
        assert_eq!(step(&mut m, &s, &k, tap), None);
        assert_eq!(m.view, View::SettingsMenu);
        let tap = tap_row(&m, SETTINGS_ITEM_FULLSCREEN);
        assert_eq!(
            step(&mut m, &s, &k, tap),
            Some(PauseAction::ToggleFullscreen)
        );
        let tap = tap_row(&m, SETTINGS_ITEM_INPUT);
        step(&mut m, &s, &k, tap);
        assert_eq!(m.view, View::InputMenu);
        let tap = tap_row(&m, INPUT_ITEM_TEST);
        step(&mut m, &s, &k, tap);
        assert_eq!(m.view, View::InputTester);

        let mut m = PauseMenu::default();
        step(&mut m, &s, &k, toggle());
        let tap = tap_row(&m, 0);
        assert_eq!(step(&mut m, &s, &k, tap), Some(PauseAction::Resume));
        assert!(!m.open);
    }

    /// Taps the middle of Settings as it is drawn in a `w` x `h` game.
    #[test]
    fn a_tap_chooses_the_row_under_it_at_every_resolution() {
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        for ((w, h), y) in HIGH_RESOLUTIONS.into_iter().zip([232.0, 348.0, 696.0]) {
            for res in [Resolution { w, h }, Resolution { w: h, h: w }] {
                let mut m = PauseMenu::default();
                step(&mut m, &s, &k, toggle());
                let tap = MenuInputs {
                    tap_y: Some(y),
                    ..Default::default()
                };
                let frame = PauseFrame {
                    screen: UiScreen::of(res),
                    ..frame(&s, &k, &p, &[])
                };
                m.update_with(tap, frame, CaptureInputs::default(), 0.016);
                assert_eq!(m.view, View::SettingsMenu, "{res:?}");
            }
        }
    }

    /// Everything the menu draws whose size depends on its content, in the
    /// font it is drawn in.
    #[test]
    fn every_screen_fits_at_high_resolutions() {
        let font = crate::font::bundled_for_measuring();
        let size = crate::font::MONOGRAM_SIZE as f32;
        let measure = |text: &str| font.measure_text(text, size, 0.0).x;
        let actions = ShownActions::default();
        let bound: Vec<(&str, &str)> = actions.iter().map(|(_, n)| (n, "Backslash")).collect();
        for (w, h) in HIGH_RESOLUTIONS {
            for res in [Resolution { w, h }, Resolution { w: h, h: w }] {
                let screen = UiScreen::of(res);
                let ui = screen.res;
                for view in [
                    View::Top,
                    View::SettingsMenu,
                    View::InputMenu,
                    View::ConfirmClearSave,
                ] {
                    let count = crate::menu_items::MENU_ITEM_LIMIT;
                    let bottom = Rows::of(view, count).unwrap().bottom();
                    assert!(bottom <= ui.h - 4.0, "{view:?} in {res:?}: {bottom}");
                }
                let x = item_x_for(ui);
                for line in hint_lines("Confirm: Triangle • Back: Square", screen, measure) {
                    assert!(x + measure(line) <= ui.w - 8.0, "{line:?} in {res:?}");
                }
                let prompt = confirm_clear::prompt_lines(screen, measure);
                assert_eq!(
                    prompt.join(" "),
                    "Wipe save data and restart the game?",
                    "{res:?}"
                );
                for line in &prompt {
                    assert!(measure(line) <= ui.w - 8.0, "{line:?} in {res:?}");
                }
                let prompt_bottom = BODY_Y + size * prompt.len() as f32;
                let first = Rows::of(View::ConfirmClearSave, 0).unwrap().y(0);
                assert!(prompt_bottom <= first, "{res:?}");
                assert!(
                    input_tester::shows_every_action(&actions, ui, measure),
                    "{res:?}"
                );
                for hints in [key_config::HINTS, pad_config::HINTS] {
                    let capture = grid::CaptureScreen {
                        ask: "Press button for",
                        short_ask: "Button",
                        rows: &bound,
                        focus: 0,
                        hints,
                    };
                    assert!(
                        capture.list(BODY_Y, ui, measure).grid.shows_all(),
                        "{res:?}"
                    );
                    for line in hints.lines(ui, measure) {
                        assert!(measure(line) <= ui.w - 8.0, "{line:?} in {res:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_tap_off_the_rows_does_nothing() {
        let s = Settings::default();
        let k = Keymap::default();
        let mut m = PauseMenu::default();
        step(&mut m, &s, &k, toggle());
        let tap = tap_row(&m, top_count_0());
        assert_eq!(step(&mut m, &s, &k, tap), None);
        assert_eq!((m.open, m.view, m.top_selected), (true, View::Top, 0));
    }

    #[test]
    fn a_tap_on_a_volume_makes_it_a_step_louder_and_wraps_to_silent() {
        let k = Keymap::default();
        let mut s = Settings::default();
        let mut m = PauseMenu::default();
        enter_settings_at(&mut m, &s, &k, 0);
        let tap = tap_row(&m, SETTINGS_ITEM_MUSIC);
        assert_eq!(
            step(&mut m, &s, &k, tap),
            Some(PauseAction::SetMusicVolume(0.0))
        );
        s.sfx_volume = 0.4;
        let tap = tap_row(&m, settings_menu::SETTINGS_ITEM_SFX);
        match step(&mut m, &s, &k, tap) {
            Some(PauseAction::SetSfxVolume(v)) => assert!((v - 0.6).abs() < 1e-5),
            other => panic!("expected SetSfxVolume, got {other:?}"),
        }
        // BTN1 on a volume still does nothing.
        assert_eq!(step(&mut m, &s, &k, btn1()), None);
    }

    #[test]
    fn clearing_the_save_by_touch_takes_a_second_tap_on_yes() {
        let s = Settings::default();
        let k = Keymap::default();
        let mut m = PauseMenu::default();
        step(&mut m, &s, &k, toggle());
        let tap = tap_row(&m, item_clear_0());
        step(&mut m, &s, &k, tap);
        assert_eq!(m.view, View::ConfirmClearSave);
        let yes = tap_row(&m, 1);
        assert_eq!(step(&mut m, &s, &k, yes), None);
        assert_eq!(m.view, View::ConfirmClearSave);
        let no = tap_row(&m, 0);
        assert_eq!(step(&mut m, &s, &k, no), None);
        assert_eq!(m.view, View::Top, "one tap on No is enough");

        let tap = tap_row(&m, item_clear_0());
        step(&mut m, &s, &k, tap);
        step(&mut m, &s, &k, yes);
        assert_eq!(step(&mut m, &s, &k, yes), Some(PauseAction::ClearSave));
    }

    #[test]
    fn backspace_backs_out_one_level_like_esc() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        enter_settings_at(&mut m, &s, &k, 0);
        assert_eq!(step(&mut m, &s, &k, backspace_press()), None);
        assert_eq!(m.view, View::Top);
        assert!(m.open);
        assert_eq!(
            step(&mut m, &s, &k, backspace_press()),
            Some(PauseAction::Resume)
        );
        assert!(!m.open);
    }

    #[test]
    fn backspace_in_key_config_undoes_instead_of_backing_out() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        open_to_key_config(&mut m, &s, &k);
        capture(&mut m, &s, &k, KeyboardKey::KEY_A);
        assert_eq!(m.key_config.as_ref().unwrap().action_index, 1);

        let p = PadMap::default();
        let cap = CaptureInputs {
            kc: KeyConfigInputs {
                backspace: true,
                ..Default::default()
            },
            ..Default::default()
        };
        m.update_with(backspace_press(), frame(&s, &k, &p, &[]), cap, 0.016);
        assert_eq!(m.view, View::KeyConfig);
        assert_eq!(m.key_config.as_ref().unwrap().action_index, 0);
    }

    #[test]
    fn backspace_in_pad_config_does_not_back_out() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        let p = PadMap::default();
        open_to_pad_config(&mut m, &s, &k, &p);
        assert_eq!(m.view, View::PadConfig);
        step_with_pad(&mut m, &s, &k, &p, backspace_press());
        assert_eq!(m.view, View::PadConfig);
    }

    /// The session calls `close()` when F5 / Ctrl+R resets the game, so
    /// the menu must come down and forget any sub-view it was in.
    #[test]
    fn close_resets_open_and_view() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        // Open and dive into a sub-view so we can prove close() resets both.
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_clear_0() {
            step(&mut m, &s, &k, down());
        }
        step(&mut m, &s, &k, btn1());
        assert!(m.open);
        assert_eq!(m.view, View::ConfirmClearSave);

        m.close();
        assert!(!m.open);
        assert_eq!(m.view, View::Top);
    }

    /// The session pauses audio while the menu is open and resumes it
    /// when it closes. F5 / Ctrl+R closes the menu before the frame's
    /// `update`, which used to swallow the close edge and leave music,
    /// synth voices and songs paused after the reset.
    #[test]
    fn close_before_update_still_reports_the_change() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        assert_eq!(m.take_open_change(), None);

        step(&mut m, &s, &k, toggle());
        assert_eq!(m.take_open_change(), Some(true));
        step(&mut m, &s, &k, MenuInputs::default());
        assert_eq!(m.take_open_change(), None);

        // Reset shortcut: close, then the frame's update runs.
        m.close();
        step(&mut m, &s, &k, MenuInputs::default());
        assert_eq!(m.take_open_change(), Some(false));
        assert_eq!(m.take_open_change(), None);
    }

    /// Closing via the menu's own Resume reports the change too.
    #[test]
    fn toggle_close_reports_the_change() {
        let mut m = PauseMenu::default();
        let s = Settings::default();
        let k = Keymap::default();
        step(&mut m, &s, &k, toggle());
        assert_eq!(m.take_open_change(), Some(true));
        step(&mut m, &s, &k, toggle());
        assert_eq!(m.take_open_change(), Some(false));
    }
}

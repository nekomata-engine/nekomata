//! Rendering helpers that live outside the main game loop: final RT-to-
//! window blit, the on-screen error overlay and a texture's source rect.

use crate::config::Resolution;
use sola_raylib::prelude::*;

/// A source rect of a texture, in texture pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SrcRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl SrcRect {
    /// All of a `width` x `height` texture.
    pub(crate) fn whole(width: i32, height: i32) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: width as f32,
            h: height as f32,
        }
    }

    /// The `size` x `size` sprite-sheet cell at column `col`, row `row`.
    pub(crate) fn cell(col: i32, row: i32, size: i32) -> Self {
        Self {
            x: (col * size) as f32,
            y: (row * size) as f32,
            w: size as f32,
            h: size as f32,
        }
    }

    /// Whether no part of it is outside `other`.
    pub(crate) fn is_inside(self, other: Self) -> bool {
        self.x >= other.x
            && self.y >= other.y
            && self.x + self.w <= other.x + other.w
            && self.y + self.h <= other.y + other.h
    }
}

/// Slack added to the fit scale before `pixel_perfect` floors it, so a
/// window a pixel short of an integer multiple still gets that multiple.
pub(crate) const PIXEL_PERFECT_EPSILON: f32 = 0.02;

/// The longest side a web canvas gets for being smaller than its game: what
/// every WebGL 2 phone can draw on, and under the area iOS allows.
const LONGEST_GROWN_SIDE: f64 = 4096.0;

/// The window size that makes a web canvas's backing store match the
/// box CSS lays the canvas out in, or `None` when it already matches or
/// the box is empty (a hidden or not-yet-laid-out canvas). On web the
/// window *is* the canvas, so following its CSS box lets the engine
/// letterbox the game and lay out the touch overlay in the space the
/// player actually sees, e.g. the bars above and below the game on a
/// portrait phone.
///
/// The backing store is the CSS box times `dpr` (devicePixelRatio), so
/// the letterbox and overlay are drawn at the screen's real pixels. It
/// grows further when the box is smaller than the game, so that the game is
/// drawn at scale 1 at least: the browser then scales the canvas down, which
/// is smoother. That growth stops at [`LONGEST_GROWN_SIDE`]: a 4K game on a
/// phone held upright would need a canvas that some phones can't make, so the
/// engine shrinks such a game itself.
/// Web-only at runtime; pure so native tests cover it.
#[cfg_attr(not(web), allow(dead_code))]
pub fn canvas_backing_size(
    css_w: f64,
    css_h: f64,
    dpr: f64,
    res: Resolution,
    current: (i32, i32),
) -> Option<(i32, i32)> {
    if css_w.round() < 1.0 || css_h.round() < 1.0 {
        return None;
    }
    let whole_game = (f64::from(res.w) / css_w).max(f64::from(res.h) / css_h);
    let grown = whole_game.min(LONGEST_GROWN_SIDE / css_w.max(css_h));
    let k = dpr.max(1.0).max(grown);
    let size = ((css_w * k).round() as i32, (css_h * k).round() as i32);
    (size != current).then_some(size)
}

/// Maps the game's render target onto the window. Returned tuple is
/// `(scale, top_left_x, top_left_y)`: the integer-or-fractional scale
/// applied to the RT, and the screen-space pixel where the scaled
/// texture's top-left corner lands. Shared with `crate::input` so mouse
/// coords can be inverted back into game space using exactly the same
/// transform that drew the frame; if these drift, click positions will
/// fall offset from where the player visually aimed.
///
/// A game larger than the window is shrunk to fit it, with `pixel_perfect`
/// too.
///
/// `res` is the configured render resolution (default 320x180;
/// overridable via `_config().game_width / game_height`).
pub fn game_view_transform(
    screen_w: i32,
    screen_h: i32,
    res: Resolution,
    pixel_perfect: bool,
) -> (f32, f32, f32) {
    let fit = (screen_w as f32 / res.w).min(screen_h as f32 / res.h);
    let mut scale = fit;
    if pixel_perfect {
        // Nudge before flooring so sub-pixel rounding in the reported window
        // size under fractional display scaling (e.g. 639px for a 640px 2x
        // window) doesn't drop 1.997 to 1x.
        scale = (fit + PIXEL_PERFECT_EPSILON).floor();
    }
    if scale < 1.0 {
        // A minimized window can be 0 pixels wide, and callers divide by this.
        scale = if fit > 0.0 { fit } else { 1.0 };
    }
    let scaled_w = res.w * scale;
    let scaled_h = res.h * scale;
    let top_left_x = (screen_w / 2) as f32 - scaled_w / 2.0;
    let top_left_y = (screen_h / 2) as f32 - scaled_h / 2.0;
    (scale, top_left_x, top_left_y)
}

/// Draws the game's render target to the screen, scaled to fit.
/// Generic over the draw handle so this composes with `RaylibShaderMode`
/// (the post-process wrapper used by `gfx.shader_set`) as well as the
/// plain `RaylibDrawHandle`.
///
/// `shake` is an offset in *game pixels* (not screen pixels) added to
/// the dest rect after upscaling, so `effect.screen_shake(t, 4)` looks
/// the same regardless of window size.
pub fn draw_render_target<D: RaylibDraw>(
    d: &mut D,
    rt: &mut RenderTexture2D,
    screen_w: i32,
    screen_h: i32,
    res: Resolution,
    pixel_perfect: bool,
    shake: (f32, f32),
) {
    let (scale, _, _) = game_view_transform(screen_w, screen_h, res, pixel_perfect);
    let scaled_w = res.w * scale;
    let scaled_h = res.h * scale;
    let (sx, sy) = shake;
    let dest_rect = Rectangle {
        x: (screen_w / 2) as f32 + sx * scale,
        y: (screen_h / 2) as f32 + sy * scale,
        width: scaled_w,
        height: scaled_h,
    };
    let origin = Vector2::new(scaled_w / 2.0, scaled_h / 2.0);

    d.draw_texture_pro(
        rt.texture(),
        Rectangle {
            x: 0.0,
            y: 0.0,
            width: res.w,
            height: -res.h,
        },
        dest_rect,
        origin,
        0.,
        Color::WHITE,
    );
}

/// Greedy word-wrap to `max_w` pixels using `measure`. Tokens longer
/// than `max_w` (Lua error chunk paths) are hard-broken per char so
/// nothing renders past the edge. Empty input lines pass through as
/// empty output lines. `measure` is a closure so tests can swap in a
/// fixed-width fake without a Font.
pub(crate) fn wrap_to_width<M: Fn(&str) -> f32>(measure: M, text: &str, max_w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        // `split_inclusive` keeps trailing whitespace attached to each
        // token so inter-word spacing survives across the wrap boundary
        // (where it would otherwise get trimmed away).
        for token in line.split_inclusive(char::is_whitespace) {
            let candidate = format!("{current}{token}");
            if measure(&candidate) <= max_w {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                out.push(current.trim().to_string());
                current.clear();
            }
            if measure(token) <= max_w {
                current.push_str(token);
                continue;
            }
            for ch in token.chars() {
                let mut trial = current.clone();
                trial.push(ch);
                if measure(&trial) > max_w && !current.is_empty() {
                    out.push(current.trim().to_string());
                    current.clear();
                }
                current.push(ch);
            }
        }
        if !current.is_empty() {
            out.push(current.trim().to_string());
        }
    }
    out
}

/// The error overlay's lines for `err` in text of `size`, at most `max_w`
/// pixels wide.
fn error_lines(font: &Font, err: &str, size: f32, max_w: f32) -> Vec<String> {
    let err = crate::font::drawable(err.to_owned());
    wrap_to_width(|s| font.measure_text(s, size, 0.0).x, &err, max_w)
}

/// Draws a full-width error banner at the bottom of the window. Shown only
/// when user Lua has errored; cleared on successful reload or F5 reset.
/// `px` is the window pixels to one font pixel
/// ([`UiScreen::message_scale`](crate::ui_scale::UiScreen::message_scale)).
pub fn draw_error_overlay(
    d: &mut RaylibDrawHandle,
    font: &Font,
    err: &str,
    screen_w: i32,
    screen_h: i32,
    px: u32,
) {
    let px = px as i32;
    let padding = 6 * px;
    let text_size = (crate::font::MONOGRAM_SIZE * px) as f32;
    let line_h = text_size + (2 * px) as f32;
    let title_gap = (4 * px) as f32;
    let footer_gap = (5 * px) as f32;
    const MAX_LINES: usize = 8;

    let max_w = ((screen_w - padding * 2).max(0)) as f32;
    let wrapped = error_lines(font, err, text_size, max_w);
    let shown = wrapped.len().min(MAX_LINES) as f32;
    let truncated = wrapped.len() > MAX_LINES;
    let footer = "fix & save to reload   \u{00b7}   Ctrl+R or F5 to reset";

    let content_h = text_size
        + title_gap
        + shown * line_h
        + if truncated { line_h } else { 0.0 }
        + footer_gap
        + text_size;
    let box_h = content_h as i32 + padding * 2;
    let box_y = screen_h - box_h;

    d.draw_rectangle(0, box_y, screen_w, box_h, Color::new(30, 10, 10, 235));
    d.draw_rectangle(0, box_y, screen_w, px, Color::new(220, 60, 60, 255));

    let mut y = (box_y + padding) as f32;
    d.draw_text_ex(
        font,
        "Lua error",
        Vector2::new(padding as f32, y),
        text_size,
        0.0,
        Color::new(220, 60, 60, 255),
    );
    y += text_size + title_gap;

    for line in wrapped.iter().take(MAX_LINES) {
        d.draw_text_ex(
            font,
            line,
            Vector2::new(padding as f32, y),
            text_size,
            0.0,
            Color::WHITE,
        );
        y += line_h;
    }
    if truncated {
        d.draw_text_ex(
            font,
            "\u{2026}",
            Vector2::new(padding as f32, y),
            text_size,
            0.0,
            Color::WHITE,
        );
        y += line_h;
    }

    y += footer_gap;
    d.draw_text_ex(
        font,
        footer,
        Vector2::new(padding as f32, y),
        text_size,
        0.0,
        Color::new(180, 180, 180, 255),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_rect_is_inside_a_texture_up_to_its_edges() {
        let inside = |x, y, w, h| SrcRect { x, y, w, h }.is_inside(SrcRect::whole(64, 32));
        assert!(inside(48.0, 16.0, 16.0, 16.0), "the last cell");
        assert!(inside(0.0, 0.0, 64.0, 32.0), "all of it");
        for (x, y, w, h) in [
            (49.0, 16.0, 16.0, 16.0),
            (48.0, 17.0, 16.0, 16.0),
            (-1.0, 0.0, 16.0, 16.0),
            (0.0, -1.0, 16.0, 16.0),
            (64.0, 0.0, 1.0, 1.0),
        ] {
            assert!(!inside(x, y, w, h), "{x}, {y}, {w}, {h}");
        }
    }

    const GAME_320: Resolution = Resolution { w: 320.0, h: 180.0 };
    const GAME_640: Resolution = Resolution { w: 640.0, h: 360.0 };

    #[test]
    fn canvas_backing_follows_a_portrait_css_box() {
        // A 640x360 backing store laid out full-viewport on a phone.
        assert_eq!(
            canvas_backing_size(412.0, 915.0, 1.0, GAME_320, (640, 360)),
            Some((412, 915))
        );
    }

    #[test]
    fn canvas_backing_scales_by_device_pixel_ratio() {
        assert_eq!(
            canvas_backing_size(412.0, 915.0, 3.0, GAME_320, (640, 360)),
            Some((1236, 2745))
        );
    }

    #[test]
    fn canvas_backing_never_shrinks_the_game_below_one_to_one() {
        // A box narrower than the game: grow the backing store until the
        // game fits at scale 1, and let the browser scale it down.
        assert_eq!(
            canvas_backing_size(390.0, 844.0, 1.0, GAME_640, (640, 360)),
            Some((640, 1385))
        );
        let (w, h) = canvas_backing_size(280.0, 600.0, 1.0, GAME_320, (640, 360)).unwrap();
        let (scale, _, _) = game_view_transform(w, h, GAME_320, false);
        assert!(scale >= 1.0 && w as f32 >= GAME_320.w, "{w}x{h} at {scale}");
    }

    #[test]
    fn canvas_backing_for_a_4k_game_on_an_upright_phone_stays_one_a_phone_can_make() {
        let game = Resolution {
            w: 3840.0,
            h: 2160.0,
        };
        let (w, h) = canvas_backing_size(390.0, 844.0, 3.0, game, (640, 360)).unwrap();
        assert_eq!((w, h), (1893, 4096));
        let (scale, _, _) = game_view_transform(w, h, game, false);
        assert!(game.w * scale <= w as f32, "the whole game shows");
    }

    #[test]
    fn canvas_backing_rounds_a_fractional_css_box() {
        assert_eq!(
            canvas_backing_size(465.68, 261.95, 1.0, GAME_320, (640, 360)),
            Some((466, 262))
        );
    }

    #[test]
    fn canvas_backing_already_matching_is_left_alone() {
        assert_eq!(
            canvas_backing_size(412.3, 914.6, 1.0, GAME_320, (412, 915)),
            None
        );
    }

    #[test]
    fn canvas_backing_ignores_an_empty_css_box() {
        // A hidden or not-yet-laid-out canvas reports 0x0.
        assert_eq!(
            canvas_backing_size(0.0, 0.0, 1.0, GAME_320, (640, 360)),
            None
        );
        assert_eq!(
            canvas_backing_size(412.0, 0.4, 1.0, GAME_320, (640, 360)),
            None
        );
    }

    /// Fixed-width measurer: every char counts as 1 unit. Lets tests
    /// use small integer widths and read the wrap behavior off the line
    /// lengths directly.
    fn ones(s: &str) -> f32 {
        s.chars().count() as f32
    }

    #[test]
    fn wraps_at_word_boundary_when_line_fits() {
        let out = wrap_to_width(ones, "the quick brown fox", 10.0);
        assert_eq!(out, vec!["the quick", "brown fox"]);
    }

    #[test]
    fn preserves_short_input_unchanged() {
        let out = wrap_to_width(ones, "hi there", 80.0);
        assert_eq!(out, vec!["hi there"]);
    }

    #[test]
    fn hard_breaks_token_longer_than_max_width() {
        // The chunk-name shape that motivates this: a single path-like
        // token wider than the box. Has to break mid-token or the box
        // can't contain it.
        let out = wrap_to_width(ones, "/very/long/path/main.lua:42", 10.0);
        assert_eq!(out, vec!["/very/long", "/path/main", ".lua:42"]);
    }

    #[test]
    fn long_token_after_short_word_starts_a_new_line_first() {
        // "ok " fits; the long token doesn't fit appended, so the short
        // word flushes first, then the long token hard-breaks on its own.
        let out = wrap_to_width(ones, "ok /very/long/path", 10.0);
        assert_eq!(out, vec!["ok", "/very/long", "/path"]);
    }

    #[test]
    fn preserves_empty_input_lines_as_blank_output_lines() {
        let out = wrap_to_width(ones, "first\n\nsecond", 80.0);
        assert_eq!(out, vec!["first", "", "second"]);
    }

    #[test]
    fn empty_input_produces_no_lines() {
        let out = wrap_to_width(ones, "", 80.0);
        assert!(out.is_empty());
    }

    #[test]
    fn honors_each_input_line_independently() {
        // Wrap is per-input-line: a newline in the source is a hard
        // break regardless of how much room is left on the current line.
        let out = wrap_to_width(ones, "ab\ncd", 80.0);
        assert_eq!(out, vec!["ab", "cd"]);
    }

    #[test]
    fn variable_width_measurer_drives_break_position() {
        // Mimic real fonts: 'm' is wider than 'i'. With max_w=4 and
        // i=1, m=3: "iiii" fits (4) but "iiiim" (4+3=7) doesn't, so
        // the wrap lands before the 'm'.
        let measure = |s: &str| {
            s.chars()
                .map(|c| if c == 'm' { 3.0 } else { 1.0 })
                .sum::<f32>()
        };
        let out = wrap_to_width(measure, "iiii m", 4.0);
        assert_eq!(out, vec!["iiii", "m"]);
    }

    const RES: Resolution = Resolution { w: 320.0, h: 180.0 };

    #[test]
    fn pixel_perfect_tolerates_fractional_rounding() {
        // 639px reported for a 640px 2x window (fractional display scaling)
        // must still land on 2x, not floor 1.997 down to 1x.
        let (scale, _, _) = game_view_transform(639, 360, RES, true);
        assert_eq!(scale, 2.0);
    }

    #[test]
    fn pixel_perfect_exact_multiple_is_integer() {
        let (scale, _, _) = game_view_transform(640, 360, RES, true);
        assert_eq!(scale, 2.0);
    }

    #[test]
    fn pixel_perfect_does_not_overshoot_small_window() {
        // A genuinely ~1.5x window stays at 1x, not bumped to 2x.
        let (scale, _, _) = game_view_transform(500, 300, RES, true);
        assert_eq!(scale, 1.0);
    }

    #[test]
    fn a_game_larger_than_the_window_shrinks_to_fit_whole() {
        let game = Resolution {
            w: 3840.0,
            h: 2160.0,
        };
        for pixel_perfect in [false, true] {
            assert_eq!(
                game_view_transform(1920, 1200, game, pixel_perfect),
                (0.5, 0.0, 60.0)
            );
        }
    }

    #[test]
    fn an_empty_window_has_a_scale_to_divide_by() {
        assert_eq!(game_view_transform(0, 0, RES, false).0, 1.0);
        assert_eq!(game_view_transform(0, 0, RES, true).0, 1.0);
    }

    #[test]
    fn non_pixel_perfect_keeps_fractional_scale() {
        let (scale, _, _) = game_view_transform(640, 360, RES, false);
        assert_eq!(scale, 2.0);
        let (scale, _, _) = game_view_transform(480, 270, RES, false);
        assert_eq!(scale, 1.5);
    }

    /// What `error(e.data)` gives with a server's message.
    #[test]
    fn an_error_with_a_zero_byte_wraps_with_a_replacement_character() {
        let font = crate::font::bundled_for_measuring();
        assert_eq!(
            error_lines(font, "_update: hi\0bye\nmore", 24.0, 1000.0),
            ["_update: hi\u{fffd}bye", "more"]
        );
    }
}

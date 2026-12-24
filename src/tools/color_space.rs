//! Color conversions for the palette editor, as pure functions: RGB to
//! HSV and back, and **lightness** and **color ramps** through OKLab
//! (<https://bottosson.github.io/posts/oklab/>). RGB here is sRGB, each
//! channel `0..=1` unless it is a stored `u8` color.

/// A stored color.
pub(crate) type Rgb8 = (u8, u8, u8);

/// Hue in degrees (`0..360`), saturation and value in `0..=100`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hsv {
    pub(crate) h: f64,
    pub(crate) s: f64,
    pub(crate) v: f64,
}

/// A color as OKLab's **lightness** (`0..=100`), chroma and hue (radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lch {
    pub(crate) l: f64,
    pub(crate) c: f64,
    pub(crate) h: f64,
}

/// A chroma this small is a grey's rounding error.
const GREY_CHROMA: f64 = 1e-6;
/// How far outside `0..=1` a linear channel may be and still count as a
/// color RGB can show: the conversion's own error on RGB's edge.
const GAMUT_SLACK: f64 = 1e-5;

pub(crate) fn to_unit((r, g, b): Rgb8) -> [f64; 3] {
    [r, g, b].map(|c| f64::from(c) / 255.0)
}

pub(crate) fn to_rgb8(rgb: [f64; 3]) -> Rgb8 {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    (r, g, b)
}

/// `rgb` as HSV; hue 0 for a grey, saturation 0 for black.
pub(crate) fn rgb_to_hsv([r, g, b]: [f64; 3]) -> Hsv {
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    let sixth = if range <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if max == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    Hsv {
        h: sixth * 60.0,
        s: if max <= 0.0 { 0.0 } else { range / max * 100.0 },
        v: max * 100.0,
    }
}

pub(crate) fn hsv_to_rgb(Hsv { h, s, v }: Hsv) -> [f64; 3] {
    let (s, v) = (s / 100.0, v / 100.0);
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h / 60.0).rem_euclid(6.0);
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f64) -> f64 {
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub(crate) fn rgb_to_lch(rgb: [f64; 3]) -> Lch {
    let [r, g, b] = rgb.map(to_linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let c = a.hypot(b);
    Lch {
        l: lightness * 100.0,
        c: if c < GREY_CHROMA { 0.0 } else { c },
        h: b.atan2(a),
    }
}

/// `lch` in linear RGB, outside `0..=1` when RGB can't show it.
fn lch_to_linear(Lch { l, c, h }: Lch) -> [f64; 3] {
    let (l, a, b) = (l / 100.0, c * h.cos(), c * h.sin());
    let long = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let medium = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let short = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short,
        -1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short,
        -0.0041960863 * long - 0.7034186147 * medium + 1.7076147010 * short,
    ]
}

/// `lch` in RGB. When RGB can't show it, its chroma is reduced until it
/// can, lightness and hue kept.
pub(crate) fn lch_to_rgb(lch: Lch) -> [f64; 3] {
    let shows = |c: f64| {
        lch_to_linear(Lch { c, ..lch })
            .iter()
            .all(|v| (-GAMUT_SLACK..=1.0 + GAMUT_SLACK).contains(v))
    };
    let mut c = lch.c;
    if !shows(c) {
        let (mut low, mut high) = (0.0, c);
        for _ in 0..32 {
            let mid = (low + high) / 2.0;
            if shows(mid) {
                low = mid;
            } else {
                high = mid;
            }
        }
        c = low;
    }
    lch_to_linear(Lch { c, ..lch }).map(|v| from_linear(v.clamp(0.0, 1.0)))
}

/// The `count` colors strictly between `from` and `to` on a **color
/// ramp**: evenly spaced on the straight line between them in OKLab, not
/// around the hue circle, so a grey end needs no hue. One RGB can't show
/// fades as in [`lch_to_rgb`].
pub(crate) fn ramp_between(from: Rgb8, to: Rgb8, count: usize) -> Vec<Rgb8> {
    let [from, to] = [from, to].map(|c| {
        let Lch { l, c, h } = rgb_to_lch(to_unit(c));
        [l, c * h.cos(), c * h.sin()]
    });
    (1..=count)
        .map(|i| {
            let t = i as f64 / (count + 1) as f64;
            let [l, a, b] = [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t);
            to_rgb8(lch_to_rgb(Lch {
                l,
                c: a.hypot(b),
                h: b.atan2(a),
            }))
        })
        .collect()
}

/// The grey that has the **lightness** of `color`.
pub(crate) fn grey_of(color: Rgb8) -> Rgb8 {
    let lch = rgb_to_lch(to_unit(color));
    to_rgb8(lch_to_rgb(Lch { c: 0.0, ..lch }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Palette;

    /// Black, white, a grey and Pico-8's colors.
    fn colors() -> Vec<Rgb8> {
        let pico8 = Palette::pico8();
        let pico8 = pico8.colors().iter().map(|c| (c.r, c.g, c.b));
        [(0, 0, 0), (255, 255, 255), (128, 128, 128)]
            .into_iter()
            .chain(pico8)
            .collect()
    }

    #[test]
    fn a_color_survives_hsv_and_back() {
        for c in colors() {
            assert_eq!(to_rgb8(hsv_to_rgb(rgb_to_hsv(to_unit(c)))), c);
        }
    }

    #[test]
    fn a_color_survives_oklab_and_back() {
        for c in colors() {
            assert_eq!(to_rgb8(lch_to_rgb(rgb_to_lch(to_unit(c)))), c);
        }
    }

    #[test]
    fn hsv_names_the_primaries_and_a_grey() {
        let hsv = |c| {
            let Hsv { h, s, v } = rgb_to_hsv(to_unit(c));
            (h.round(), s.round(), v.round())
        };
        assert_eq!(hsv((255, 0, 0)), (0.0, 100.0, 100.0));
        assert_eq!(hsv((0, 255, 0)), (120.0, 100.0, 100.0));
        assert_eq!(hsv((0, 0, 255)), (240.0, 100.0, 100.0));
        assert_eq!(hsv((255, 0, 77)), (342.0, 100.0, 100.0));
        assert_eq!(hsv((128, 128, 128)), (0.0, 0.0, 50.0));
        assert_eq!(hsv((0, 0, 0)), (0.0, 0.0, 0.0));
    }

    #[test]
    fn lightness_is_how_bright_a_color_looks() {
        let lightness = |c| rgb_to_lch(to_unit(c)).l.round();
        assert_eq!(lightness((0, 0, 0)), 0.0);
        assert_eq!(lightness((255, 255, 255)), 100.0);
        // Both have an HSV value of 100.
        assert_eq!(lightness((255, 255, 0)), 97.0);
        assert_eq!(lightness((0, 0, 255)), 45.0);
    }

    #[test]
    fn the_grey_of_a_color_has_its_lightness() {
        for c in colors() {
            let grey = grey_of(c);
            assert!(grey.0 == grey.1 && grey.1 == grey.2, "{grey:?}");
            let l = |c| rgb_to_lch(to_unit(c)).l;
            assert!((l(grey) - l(c)).abs() < 0.5, "{c:?} {grey:?}");
        }
    }

    #[test]
    fn a_ramp_steps_evenly_in_a_straight_line_between_its_ends() {
        // Worked out apart from this code, from OKLab's published matrices.
        let expected = [(0x9f, 0x59, 0x59), (0xc0, 0x89, 0x57), (0xe0, 0xba, 0x4c)];
        let ramp = ramp_between((0x7e, 0x25, 0x53), (0xff, 0xec, 0x27), 3);
        assert_eq!(ramp.len(), 3);
        for (got, want) in ramp.iter().zip(expected) {
            let near = |a: u8, b: u8| a.abs_diff(b) <= 1;
            assert!(
                near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2),
                "{ramp:x?}"
            );
        }
    }
}

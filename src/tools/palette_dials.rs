//! The values the palette editor's **encoders** show and set for one
//! color: its RGB and HSV channels and its **lightness**.
//!
//! A stored color is 8-bit RGB, which forgets things the encoders need:
//! a grey has no hue, black no saturation, white no strength to come back
//! to. [`Dials`] keeps them beside the color, so turning a value down and
//! up again brings the color back.

use super::color_space::{self as space, Hsv, Lch, Rgb8};
use super::encoder::geometry::{Curve, Scale, Snap};

/// One value of a color, set by an **encoder**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    R,
    G,
    B,
    /// HSV's hue, in degrees.
    H,
    /// HSV's saturation, 0 to 100.
    S,
    /// HSV's value, 0 to 100.
    V,
    /// **Lightness**, 0 to 100.
    Lightness,
}

impl Channel {
    pub(crate) const RGB: [Channel; 3] = [Channel::R, Channel::G, Channel::B];
    pub(crate) const HSV: [Channel; 3] = [Channel::H, Channel::S, Channel::V];

    /// The channel's top value; each starts at 0.
    fn max(self) -> u16 {
        match self {
            Channel::R | Channel::G | Channel::B => 255,
            Channel::H => 359,
            Channel::S | Channel::V | Channel::Lightness => 100,
        }
    }

    /// How the encoder's sweep maps onto the channel. Shift snaps R, G and
    /// B to a doubled hex digit (`00`, `11`, … `ff`), hue to 15 degrees
    /// and the others to 5.
    pub(crate) fn scale(self) -> Scale {
        let (step, per_unit) = match self {
            Channel::R | Channel::G | Channel::B => (17.0, 1.0),
            // Finer than the whole numbers shown, so a drag back to where
            // it began ends on the color it began on.
            Channel::H => (15.0, 100.0),
            Channel::S | Channel::V | Channel::Lightness => (5.0, 100.0),
        };
        Scale {
            curve: Curve::Linear {
                min: 0.0,
                max: f32::from(self.max()),
            },
            snap: Snap::Step(step),
            per_unit,
        }
    }

    /// The value `typed` in the channel's box, or why the text isn't one.
    pub(crate) fn typed(self, typed: &str) -> Result<f32, String> {
        let typed = typed.trim();
        typed
            .parse::<u16>()
            .ok()
            .filter(|v| *v <= self.max())
            .map(f32::from)
            .ok_or_else(|| format!("`{typed}` isn't 0 to {}", self.max()))
    }

    /// `value` as the tab shows it: a whole number.
    pub(crate) fn shown(self, value: f32) -> String {
        value.round().min(f32::from(self.max())).to_string()
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Channel::R => "R",
            Channel::G => "G",
            Channel::B => "B",
            Channel::H => "H",
            Channel::S => "S",
            Channel::V => "V",
            Channel::Lightness => "light",
        }
    }
}

/// A color as its encoders show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dials {
    rgb: Rgb8,
    /// Its hue outlives a grey, and its saturation black.
    hsv: Hsv,
    /// Its chroma and hue are what turning the lightness keeps, even
    /// where RGB can't show that much chroma.
    lch: Lch,
}

impl Dials {
    /// The dials of a stored color, with nothing remembered.
    pub(crate) fn of(rgb: Rgb8) -> Self {
        let unit = space::to_unit(rgb);
        Dials {
            rgb,
            hsv: space::rgb_to_hsv(unit),
            lch: space::rgb_to_lch(unit),
        }
    }

    pub(crate) fn rgb(self) -> Rgb8 {
        self.rgb
    }

    pub(crate) fn get(self, channel: Channel) -> f32 {
        let (r, g, b) = self.rgb;
        match channel {
            Channel::R => f32::from(r),
            Channel::G => f32::from(g),
            Channel::B => f32::from(b),
            Channel::H => self.hsv.h as f32,
            Channel::S => self.hsv.s as f32,
            Channel::V => self.hsv.v as f32,
            Channel::Lightness => self.lch.l as f32,
        }
    }

    /// The dials with `channel` set to `value`. An RGB channel sets a
    /// color with nothing remembered.
    pub(crate) fn set(self, channel: Channel, value: f32) -> Self {
        let (r, g, b) = self.rgb;
        let wide = f64::from(value);
        match channel {
            Channel::R => Self::of((value as u8, g, b)),
            Channel::G => Self::of((r, value as u8, b)),
            Channel::B => Self::of((r, g, value as u8)),
            Channel::H => Self::of_hsv(Hsv {
                h: wide,
                ..self.hsv
            }),
            Channel::S => Self::of_hsv(Hsv {
                s: wide,
                ..self.hsv
            }),
            Channel::V => Self::of_hsv(Hsv {
                v: wide,
                ..self.hsv
            }),
            Channel::Lightness => self.with_lightness(wide),
        }
    }

    fn of_hsv(hsv: Hsv) -> Self {
        let rgb = space::to_rgb8(space::hsv_to_rgb(hsv));
        // Black has no strength of its own: the lightness encoder brings
        // it back as strong as its hue and saturation get.
        let strong = if rgb == (0, 0, 0) {
            Hsv { v: 100.0, ..hsv }
        } else {
            hsv
        };
        let lightness = space::rgb_to_lch(space::to_unit(rgb)).l;
        Dials {
            rgb,
            hsv,
            lch: Lch {
                l: lightness,
                ..space::rgb_to_lch(space::hsv_to_rgb(strong))
            },
        }
    }

    fn with_lightness(self, l: f64) -> Self {
        let lch = Lch { l, ..self.lch };
        let unit = space::lch_to_rgb(lch);
        let rgb = space::to_rgb8(unit);
        let mut hsv = space::rgb_to_hsv(unit);
        if rgb.0 == rgb.1 && rgb.1 == rgb.2 {
            hsv.h = self.hsv.h;
        }
        if rgb == (0, 0, 0) {
            hsv.s = self.hsv.s;
        }
        Dials { rgb, hsv, lch }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb8 = (0xff, 0x00, 0x4d);
    const BLUE: Rgb8 = (0x29, 0xad, 0xff);

    /// `dials` as the tab shows them.
    fn shown(dials: Dials, channels: [Channel; 3]) -> [String; 3] {
        channels.map(|c| c.shown(dials.get(c)))
    }

    fn near(a: Rgb8, b: Rgb8) -> bool {
        a.0.abs_diff(b.0) <= 1 && a.1.abs_diff(b.1) <= 1 && a.2.abs_diff(b.2) <= 1
    }

    /// The OKLab hue of `rgb`, in degrees.
    fn hue(rgb: Rgb8) -> f64 {
        space::rgb_to_lch(space::to_unit(rgb)).h.to_degrees()
    }

    #[test]
    fn a_lightness_rgb_cannot_show_in_full_color_fades_and_keeps_the_hue() {
        for (from, to) in [(RED, (0xff, 0xb9, 0xba)), (BLUE, (0x9f, 0xd5, 0xff))] {
            let dials = Dials::of(from).set(Channel::Lightness, 85.0);
            assert!(near(dials.rgb(), to), "{:?}", dials.rgb());
            assert!((hue(dials.rgb()) - hue(from)).abs() < 1.5);
            let got = Dials::of(dials.rgb()).get(Channel::Lightness);
            assert!((got - 85.0).abs() < 0.5, "{got}");
        }
    }

    #[test]
    fn lightness_ends_at_black_and_white() {
        for from in [RED, BLUE, (0, 0, 255), (128, 128, 128)] {
            let at = |l| Dials::of(from).set(Channel::Lightness, l).rgb();
            assert_eq!(at(0.0), (0, 0, 0));
            assert_eq!(at(100.0), (255, 255, 255));
        }
    }

    #[test]
    fn a_value_turned_to_its_end_and_back_brings_the_color_back() {
        for from in [RED, BLUE, (0, 135, 81), (131, 118, 156)] {
            for (channel, end) in [
                (Channel::S, 0.0),
                (Channel::V, 0.0),
                (Channel::Lightness, 0.0),
                (Channel::Lightness, 100.0),
            ] {
                let start = Dials::of(from);
                let back = start.set(channel, end).set(channel, start.get(channel));
                assert_eq!(back.rgb(), from, "{channel:?} to {end}");
            }
        }
    }

    #[test]
    fn a_white_from_the_lightness_encoder_keeps_its_hue_for_hsv() {
        let white = Dials::of(BLUE).set(Channel::Lightness, 100.0);
        let h = Dials::of(white.set(Channel::S, 80.0).rgb()).get(Channel::H);
        assert!((h - Dials::of(BLUE).get(Channel::H)).abs() < 2.0, "{h}");
    }

    #[test]
    fn a_black_from_the_value_encoder_keeps_its_hue_for_lightness() {
        let black = Dials::of(RED).set(Channel::V, 0.0);
        assert_eq!(black.rgb(), (0, 0, 0));
        let red = black.set(Channel::Lightness, 50.0).rgb();
        assert!((hue(red) - hue(RED)).abs() < 1.5, "{red:?}");
    }

    #[test]
    fn a_color_turned_grey_by_saturation_stays_grey_at_any_lightness() {
        let grey = Dials::of(RED).set(Channel::S, 0.0);
        let (r, g, b) = grey.set(Channel::Lightness, 40.0).rgb();
        assert!(r == g && g == b);
    }

    #[test]
    fn turning_one_hsv_channel_leaves_the_others_as_shown() {
        let mut dials = Dials::of((41, 40, 37));
        let [_, s, v] = shown(dials, Channel::HSV);
        for h in 0..=359 {
            dials = dials.set(Channel::H, h as f32);
            assert_eq!(
                shown(dials, Channel::HSV),
                [h.to_string(), s.clone(), v.clone()]
            );
        }
    }

    #[test]
    fn a_grey_with_nothing_remembered_shows_hue_0() {
        assert_eq!(shown(Dials::of((99, 99, 99)), Channel::HSV)[0], "0");
    }

    #[test]
    fn a_hue_that_rounds_past_359_shows_359() {
        assert_eq!(Channel::H.shown(359.8), "359");
    }

    #[test]
    fn a_typed_value_is_a_whole_number_in_the_channels_range() {
        assert_eq!(Channel::G.typed(" 255 "), Ok(255.0));
        assert_eq!(Channel::H.typed("359"), Ok(359.0));
        assert_eq!(Channel::Lightness.typed("85"), Ok(85.0));
        for (channel, bad, range) in [
            (Channel::R, "256", "0 to 255"),
            (Channel::H, "360", "0 to 359"),
            (Channel::S, "101", "0 to 100"),
            (Channel::V, "-1", "0 to 100"),
            (Channel::Lightness, "bright", "0 to 100"),
            (Channel::Lightness, "", "0 to 100"),
        ] {
            let refusal = channel.typed(bad).unwrap_err();
            assert!(refusal.contains(range), "{refusal}");
        }
    }
}

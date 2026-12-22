//! A sample's waveform as the instrument screen draws it: for each column
//! of the drawing, the lowest and highest value the frames under it
//! reach, per channel, and where the part's sample controls fall on it
//! ([`Marks`]). No drawing, so it is tested here.

use super::instrument_doc::PartDoc;
use crate::sample::SampleData;

/// A sample's outline at some width: one lane per channel (two for a
/// stereo file), each a `(low, high)` pair per column, in `-1.0..=1.0`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Waveform {
    pub lanes: Vec<Vec<(f32, f32)>>,
}

impl Waveform {
    /// The outline of `data` across `columns` columns. Every frame falls
    /// under one column; a sample shorter than the drawing spreads each
    /// frame over the columns it covers. An empty sample is flat.
    pub(crate) fn of(data: &SampleData, columns: usize) -> Self {
        let channels = if data.is_stereo() { 2 } else { 1 };
        let frames = data.frames();
        let mut lanes = vec![Vec::with_capacity(columns); channels];
        for column in 0..columns {
            let first = column * frames / columns;
            // At least the frame the column sits on.
            let end = ((column + 1) * frames / columns).max(first + 1).min(frames);
            let mut low = [0.0f32; 2];
            let mut high = [0.0f32; 2];
            if first < end {
                low = [f32::MAX; 2];
                high = [f32::MIN; 2];
            }
            for i in first..end {
                let (l, r) = data.frame(i);
                for (c, v) in [l, r].into_iter().enumerate() {
                    low[c] = low[c].min(v);
                    high[c] = high[c].max(v);
                }
            }
            for (c, lane) in lanes.iter_mut().enumerate() {
                lane.push((low[c], high[c]));
            }
        }
        Waveform { lanes }
    }
}

/// Where a sample part's controls fall on its waveform, each a fraction
/// of the whole sample: the slice points between its slices, and in each
/// slice (the whole sample when unsliced) where its stretch starts, where
/// its loop starts and where the stretch ends. Kept inside the sample and
/// the loop inside the stretch, as the mixer plays them, before rounding
/// to whole frames.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Marks {
    pub slices: Vec<f32>,
    pub start: Vec<f32>,
    pub loop_start: Vec<f32>,
    pub end: Vec<f32>,
}

impl Marks {
    pub(crate) fn of(part: &PartDoc) -> Self {
        let n = usize::from(part.slices.max(1));
        let unit = |v: f32| v.clamp(0.0, 1.0);
        let begin = unit(part.start);
        let end = unit(begin + unit(part.length)).max(begin);
        let loop_start = unit(part.loop_start).clamp(begin, end);
        let width = 1.0 / n as f32;
        let each = |at: f32| (0..n).map(|k| (k as f32 + at) * width).collect();
        Marks {
            slices: (1..n).map(|k| k as f32 * width).collect(),
            start: each(begin),
            loop_start: each(loop_start),
            end: each(end),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{test_support::wav16, wav};

    fn sample(channels: u16, values: &[i16]) -> SampleData {
        wav::read(wav16(44_100, channels, values)).unwrap()
    }

    const HALF: f32 = 16384.0 / 32768.0;

    #[test]
    fn each_column_spans_the_frames_under_it() {
        let data = sample(1, &[0, 16384, -16384, 0, 0, 0, 16384, 16384]);
        let wave = Waveform::of(&data, 4);
        assert_eq!(
            wave.lanes,
            [vec![(0.0, HALF), (-HALF, 0.0), (0.0, 0.0), (HALF, HALF)]]
        );
    }

    #[test]
    fn a_stereo_sample_has_a_lane_per_channel() {
        // Left rises, right falls.
        let data = sample(2, &[0, 0, 16384, -16384]);
        let wave = Waveform::of(&data, 2);
        assert_eq!(
            wave.lanes,
            [
                vec![(0.0, 0.0), (HALF, HALF)],
                vec![(0.0, 0.0), (-HALF, -HALF)]
            ]
        );
    }

    #[test]
    fn a_sample_shorter_than_the_drawing_fills_every_column() {
        let data = sample(1, &[16384, -16384]);
        let wave = Waveform::of(&data, 4);
        assert_eq!(
            wave.lanes,
            [vec![
                (HALF, HALF),
                (HALF, HALF),
                (-HALF, -HALF),
                (-HALF, -HALF)
            ]]
        );
    }

    #[test]
    fn an_empty_sample_is_flat() {
        let data = sample(1, &[]);
        assert_eq!(Waveform::of(&data, 3).lanes, [vec![(0.0, 0.0); 3]]);
    }

    mod marks {
        use super::super::Marks;
        use crate::tools::instrument_doc::{PartDoc, load};

        fn part(fields: &str) -> PartDoc {
            load(&format!("return {{ sample = \"kick\", {fields} }}"))
                .unwrap()
                .first
        }

        #[test]
        fn a_whole_sample_marks_its_start_its_end_and_no_slices() {
            let m = Marks::of(&part(""));
            assert_eq!(m.slices, Vec::<f32>::new());
            assert_eq!(
                (m.start, m.loop_start, m.end),
                (vec![0.0], vec![0.0], vec![1.0])
            );
        }

        #[test]
        fn start_loop_start_and_length_mark_where_the_stretch_plays() {
            let m = Marks::of(&part("start = 0.25, loop_start = 0.5, length = 0.5"));
            assert_eq!(
                (m.start, m.loop_start, m.end),
                (vec![0.25], vec![0.5], vec![0.75])
            );
        }

        #[test]
        fn the_marks_stay_inside_the_sample_and_the_loop_inside_the_stretch() {
            // Played as the mixer plays them: the end stops at the
            // sample's, the loop starts no earlier than the stretch.
            let m = Marks::of(&part("start = 0.5, loop_start = 0.25, length = 1"));
            assert_eq!(
                (m.start, m.loop_start, m.end),
                (vec![0.5], vec![0.5], vec![1.0])
            );
        }

        #[test]
        fn a_sliced_sample_marks_each_slice_and_the_stretch_in_each() {
            let m = Marks::of(&part("slices = 4, start = 0.5"));
            assert_eq!(m.slices, [0.25, 0.5, 0.75]);
            assert_eq!(m.start, [0.125, 0.375, 0.625, 0.875]);
            assert_eq!(m.end, [0.25, 0.5, 0.75, 1.0]);
        }
    }
}

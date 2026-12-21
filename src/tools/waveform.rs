//! A sample's waveform as the instrument screen draws it: for each column
//! of the drawing, the lowest and highest value the frames under it
//! reach, per channel. No drawing, so it is tested here.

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
}

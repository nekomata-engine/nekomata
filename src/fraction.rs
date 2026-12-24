//! A **part**'s control carried by its note-on in two bytes.

/// A part's control `0..=1` (its degrade, a position in its sample) in
/// 32768ths, so halves and quarters stay exact: two bytes, so the note-on
/// carrying it stays within the event ring's slot size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fraction(u16);

impl Fraction {
    pub(crate) const ZERO: Self = Self(0);

    /// What a whole is, in the fraction's units.
    const ONE: f32 = 32768.0;

    /// The nearest fraction to `v`, clamped to `0..=1`; a NaN is `0`.
    pub(crate) fn new(v: f32) -> Self {
        let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
        Self((v * Self::ONE).round() as u16)
    }

    /// The fraction as `0.0..=1.0`.
    pub(crate) fn get(self) -> f32 {
        f32::from(self.0) / Self::ONE
    }
}

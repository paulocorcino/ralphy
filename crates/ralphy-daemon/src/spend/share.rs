//! The one computation of a share. The daemon sends each figure as a number, and
//! the page writes it in the format of the browser (`wb-number.ts`).

/// `part / whole` as `0.0..=1.0`, and `0.0` for an empty whole — a share of
/// nothing is not a share, and `NaN` would reach a bar's width.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a share for a bar or a percentage; a loss above 2^53 is far below its precision"
)]
pub(crate) fn share_of(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

//! The size limit of an answer about one container (ADR-0105 D21).

use serde::Serialize;

/// Kept for what the daemon writes around the answer: the IDs and the state.
const AROUND: usize = 1024;

/// The bytes that the lists of an answer may still take.
pub(super) struct Room {
    left: usize,
    cut: bool,
}

impl Room {
    /// What `answer`, whose lists are empty, leaves of `most` bytes of JSON.
    pub(super) fn around<T: Serialize>(answer: &T, most: usize) -> Self {
        Self {
            left: most.saturating_sub(AROUND).saturating_sub(size(answer)),
            cut: false,
        }
    }

    /// Whether an item was left out.
    pub(super) fn is_cut(&self) -> bool {
        self.cut
    }

    /// The items of `list` that fit, from the first on.
    pub(super) fn keep<T: Serialize>(&mut self, mut list: Vec<T>) -> Vec<T> {
        let mut fit = 0;
        for item in &list {
            let with_comma = size(item).saturating_add(1);
            let Some(left) = self.left.checked_sub(with_comma) else {
                self.cut = true;
                break;
            };
            self.left = left;
            fit += 1;
        }
        list.truncate(fit);
        list
    }
}

/// The bytes of `value` as JSON. One that is not JSON does not fit anywhere.
fn size<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |json| json.len())
}

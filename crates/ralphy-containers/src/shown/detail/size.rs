//! The size limit of a detail answer (ADR-0105 D21).

use serde::Serialize;

use super::ContainerDetail;

/// Kept for what the daemon writes around the detail: the IDs and the state.
const AROUND: usize = 1024;

/// `detail` in at most `most` bytes of JSON. Whole items leave the ends of the
/// lists; the longest lists come last, so they lose the most.
pub(super) fn cut(mut detail: ContainerDetail, most: usize) -> ContainerDetail {
    let lists = (
        std::mem::take(&mut detail.ports),
        std::mem::take(&mut detail.networks),
        std::mem::take(&mut detail.mounts),
        std::mem::take(&mut detail.environment),
        std::mem::take(&mut detail.labels),
    );
    let mut room = Room {
        left: most.saturating_sub(AROUND).saturating_sub(size(&detail)),
        cut: false,
    };
    detail.ports = room.keep(lists.0);
    detail.networks = room.keep(lists.1);
    detail.mounts = room.keep(lists.2);
    detail.environment = room.keep(lists.3);
    detail.labels = room.keep(lists.4);
    detail.truncated = room.cut;
    detail
}

struct Room {
    left: usize,
    cut: bool,
}

impl Room {
    /// The items of `list` that fit, from the first on.
    fn keep<T: Serialize>(&mut self, mut list: Vec<T>) -> Vec<T> {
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

//! Which image is built on which. No field of the list says it (`ParentId` names a
//! layer of the builder, and `BuildKit` names none), so the histories are compared.

use std::collections::BTreeMap;

use bollard::models::{ImageHistoryResponseItem, ImageSummary};
use futures_util::stream::{self, StreamExt as _};

use super::AT_ONCE;
use crate::origin::is_older_end;
use crate::shown::plain_id;
use crate::Engine;

impl Engine {
    /// By the ID of an image, the IDs of those built on it, among the newest ones.
    /// `None` when the histories were not read in time.
    pub(super) async fn built_on(
        &self,
        images: &[ImageSummary],
    ) -> Option<BTreeMap<String, Vec<String>>> {
        let mut newest: Vec<&ImageSummary> = images.iter().collect();
        newest.sort_by_key(|image| std::cmp::Reverse(image.created));
        newest.truncate(self.limits().compared);
        let read: Vec<_> = newest
            .into_iter()
            .map(|image| self.history_of(&image.id))
            .collect();
        let read = stream::iter(read).buffer_unordered(AT_ONCE).collect();
        let histories: Vec<Option<_>> = self.extra(async { Ok(read.await) }).await?;
        Some(compared(
            &histories.into_iter().flatten().collect::<Vec<_>>(),
        ))
    }

    /// The history of the image `id`; `None` when the engine gives none.
    async fn history_of(&self, id: &str) -> Option<(String, Vec<ImageHistoryResponseItem>)> {
        let history = self.history(plain_id(id)).await;
        history.ok().map(|history| (id.to_owned(), history))
    }
}

fn compared(
    histories: &[(String, Vec<ImageHistoryResponseItem>)],
) -> BTreeMap<String, Vec<String>> {
    let on = |base: &[ImageHistoryResponseItem]| {
        let built = histories
            .iter()
            .filter(|(_, history)| is_older_end(base, history));
        let mut built: Vec<String> = built.map(|(id, _)| id.clone()).collect();
        built.sort();
        built
    };
    let images = histories.iter();
    images
        .map(|(id, history)| (id.clone(), on(history)))
        .collect()
}

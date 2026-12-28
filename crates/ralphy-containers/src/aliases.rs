//! The other names of containers on their networks, for the detail of a network
//! and for the neighbors of a container.

use std::collections::{BTreeSet, HashMap};

use bollard::models::EndpointSettings;
use futures_util::stream::{self, StreamExt as _};

use crate::Engine;

/// By container ID, then by network name.
pub(crate) type Aliases = HashMap<String, HashMap<String, Vec<String>>>;

/// The containers whose names are asked for in one answer.
const MOST_ASKED: usize = 64;
/// The inspects that are made at the same time.
const AT_ONCE: usize = 8;

/// The other names that `endpoint` has, each once, in order.
pub(crate) fn names_of(endpoint: &EndpointSettings) -> Vec<String> {
    let mut names = endpoint.aliases.clone().unwrap_or_default();
    names.sort();
    names.dedup();
    names
}

impl Engine {
    /// The names of the first of `containers`, which only its inspect gives: the
    /// container list of Docker 28.1.1 has none (measured). One that cannot be read
    /// in [`crate::Limits::extra`] has none.
    pub(crate) async fn aliases(&self, containers: BTreeSet<String>) -> Aliases {
        // Collected first: a lazy `map` over borrows makes a future that is not `Send`.
        let read: Vec<_> = containers
            .into_iter()
            .take(MOST_ASKED)
            .map(|id| self.aliases_of(id))
            .collect();
        stream::iter(read)
            .buffer_unordered(AT_ONCE)
            .take_until(tokio::time::sleep(self.limits().extra))
            .filter_map(std::future::ready)
            .collect()
            .await
    }

    async fn aliases_of(&self, id: String) -> Option<(String, HashMap<String, Vec<String>>)> {
        let inspected = self.extra(self.inspect(&id)).await?;
        let networks = inspected.network_settings?.networks?;
        let names = networks
            .into_iter()
            .map(|(network, endpoint)| (network, names_of(&endpoint)));
        Some((id, names.collect()))
    }
}

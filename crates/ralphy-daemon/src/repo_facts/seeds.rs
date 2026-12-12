//! Flights with reads already kept, for the tests of other modules.

use std::sync::Arc;
use std::time::Duration;

use ralphy_git_read::Head;

use super::{lock, ReadCost, RepoFacts, RepoFactsFlight};

/// A flight that keeps its reads for good, holding one read of repo `id`.
pub(crate) async fn flight_keeping_a_read_of(id: &str) -> Arc<RepoFactsFlight> {
    let flight = Arc::new(RepoFactsFlight::with_ttl(Duration::from_secs(600)));
    read_again_of(&flight, id).await;
    flight
}

/// Asks `flight` for repo `id`; a read is started only when none is kept.
pub(crate) async fn read_again_of(flight: &RepoFactsFlight, id: &str) {
    let facts = facts_on_main();
    let kept = flight
        .flight
        .get(id.to_owned(), || async { Ok(Arc::new(facts)) });
    kept.await.expect("the test read cannot fail");
}

/// The facts of a clean repo on `main`, read now.
fn facts_on_main() -> RepoFacts {
    RepoFacts {
        head: Head::Branch {
            name: "main".to_owned(),
        },
        dirty: false,
        remote: None,
        read_at: jiff::Timestamp::now().to_string(),
    }
}

/// Gives repo `id` a last read on `main`, ended now, with an average of `average_ms`.
pub(crate) fn seed_a_read_of(flight: &RepoFactsFlight, id: &str, average_ms: u32) {
    let facts = facts_on_main();
    lock(&flight.last).insert(id.to_owned(), Arc::new(facts));
    let read_at = tokio::time::Instant::now();
    lock(&flight.cost).insert(
        id.to_owned(),
        ReadCost {
            average_ms,
            read_at,
        },
    );
}

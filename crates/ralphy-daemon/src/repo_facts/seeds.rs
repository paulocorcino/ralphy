//! Flights with reads already kept, for the tests of other modules.

use std::sync::Arc;
use std::time::Duration;

use ralphy_git_read::Head;

use super::{lock, ReadCost, RepoFacts, RepoFactsFlight, READS_BEFORE_EXPENSIVE};

/// A flight that keeps its reads for good, holding one read of repo `id`.
pub(crate) async fn flight_keeping_a_read_of(id: &str) -> Arc<RepoFactsFlight> {
    let flight = Arc::new(RepoFactsFlight::with_ttl(
        Duration::from_secs(600),
        tokio::sync::broadcast::channel(1).0,
    ));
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

/// Gives repo `id` at `path` enough reads on `main`, the last ended now, to
/// make an average of `average_ms`.
pub(crate) fn seed_a_read_of(flight: &RepoFactsFlight, id: &str, path: &str, average_ms: u32) {
    let facts = facts_on_main();
    lock(&flight.last).insert(id.to_owned(), Arc::new(facts));
    lock(&flight.paths).insert(id.to_owned(), path.to_owned());
    let read_at = tokio::time::Instant::now();
    lock(&flight.cost).insert(
        id.to_owned(),
        ReadCost {
            average_ms,
            reads: READS_BEFORE_EXPENSIVE,
            read_at,
        },
    );
}

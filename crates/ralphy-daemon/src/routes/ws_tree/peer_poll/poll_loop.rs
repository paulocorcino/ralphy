//! The poll loop of one peer tree poller: post a poll, hand its dirs to the
//! browser connection, pause, and post again; and the close of the poller.

use std::time::Instant;

use super::reply::{read_poll_reply, PollReply};
use super::{
    next_poll_delay, CatchUp, PeerNudges, PeerTreePoller, PeerWatchSet, PollCycle,
    PEER_POLL_DEADLINE, PEER_POLL_WINDOW_MS,
};
use crate::peer;

/// Post one poll. `None` when the watch set moved first.
///
/// A poll names its watch set, so the peer only ever learns about a dir a
/// REQUEST mentioned. A folder expanded while a poll is in flight would
/// otherwise go unwatched until that poll's window ran out — and the first poll
/// of all races the browser's opening burst of `watch` frames, so the tree
/// opened blind for a full window. Abandon the question that is already out of
/// date and ask the new one.
async fn poll_until_set_moves(
    peer: &peer::PeerDescriptor,
    slug: &str,
    sub: &str,
    set: &PeerWatchSet,
) -> Option<anyhow::Result<(u16, Vec<u8>)>> {
    let body = serde_json::json!({
        "sub": sub,
        "repo": slug,
        "paths": set.snapshot(),
        "runs": set.runs(),
        "timeout_ms": PEER_POLL_WINDOW_MS,
    });
    let request =
        peer::client::post_json_timeout(peer, "/api/peer/tree/poll", &body, PEER_POLL_DEADLINE);
    tokio::pin!(request);
    tokio::select! {
        answer = &mut request => Some(answer),
        () = set.changed.notified() => None,
    }
}

/// The repo a peer poller watches: the reference its logs name it by, and
/// the slug the peer knows it by.
pub(crate) struct PolledRepo {
    pub(crate) repo_ref: String,
    pub(crate) slug: String,
}

pub(crate) fn spawn_peer_tree_poller(
    mut peer: peer::PeerDescriptor,
    repo: PolledRepo,
    sub: String,
    set: PeerWatchSet,
    nudges: PeerNudges,
) -> tokio::task::JoinHandle<()> {
    let PolledRepo { repo_ref, slug } = repo;
    tokio::spawn(async move {
        // Counted so a peer that is simply down is reported ONCE rather than
        // every three seconds for as long as the workbench stays open.
        let mut failures: u32 = 0;
        let mut catch_up = CatchUp::default();
        loop {
            let started = Instant::now();
            let Some(answer) = poll_until_set_moves(&peer, &slug, &sub, &set).await else {
                tracing::debug!(
                    repo = %repo_ref,
                    sub = %sub,
                    "peer tree poll restarted: the watch set moved"
                );
                failures = 0;
                pause(PollCycle::Restarted).await;
                continue;
            };
            let reply = read_poll_reply(answer, &repo_ref, failures);
            let cycle = reply.cycle;
            failures = next_failures(failures, cycle);
            if !deliver(&nudges, reply, &mut catch_up, &set) {
                return;
            }
            tracing::debug!(
                repo = %repo_ref,
                sub = %sub,
                cycle = ?cycle,
                took_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "peer tree poll cycle"
            );
            pause(cycle).await;
            peer = peer_after(peer, cycle).await;
        }
    })
}

/// The failure streak after a cycle: one longer after a failed or unreadable
/// poll, back to zero after any other.
fn next_failures(failures: u32, cycle: PollCycle) -> u32 {
    match cycle {
        PollCycle::Failed | PollCycle::Unreadable => failures.saturating_add(1),
        PollCycle::Changed | PollCycle::Quiet | PollCycle::Restarted => 0,
    }
}

/// Hand the dirs of one answer to the watchers, then the whole watch set when a
/// catch-up is owed. False once no watcher is left.
fn deliver(
    nudges: &PeerNudges,
    reply: PollReply,
    catch_up: &mut CatchUp,
    set: &PeerWatchSet,
) -> bool {
    let PollReply { cycle, dirty } = reply;
    if !nudges.send(&dirty) {
        return false;
    }
    // The browser re-reads each nudged dir, and that read is idempotent,
    // so a dir the peer also named in this answer costs one extra read.
    !catch_up.after(cycle) || nudges.send(&set.snapshot())
}

/// The peer to ask after `cycle`: it can have a new token since the poller started.
async fn peer_after(peer: peer::PeerDescriptor, cycle: PollCycle) -> peer::PeerDescriptor {
    if cycle == PollCycle::Failed {
        return peer::renew::as_stored(peer).await;
    }
    peer
}

/// Wait out the pause that follows `cycle`.
async fn pause(cycle: PollCycle) {
    let delay = next_poll_delay(cycle);
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
}

pub(crate) fn close_peer_tree_poller(poller: PeerTreePoller) {
    poller.task.abort();
    tokio::spawn(async move {
        let body = serde_json::json!({ "sub": poller.sub });
        let peer = peer::renew::as_stored(poller.peer).await;
        let closed = peer::client::post_json(&peer, "/api/peer/tree/close", &body).await;
        log_unconfirmed_close(&peer.daemon_id, &poller.sub, closed);
    });
}

/// Say when the peer did not confirm a close. Its subscription then holds its
/// watches until the peer's idle sweep ends it.
fn log_unconfirmed_close(peer: &str, sub: &str, closed: anyhow::Result<(u16, Vec<u8>)>) {
    match closed {
        Ok((200, _)) => {}
        Ok((code, _)) => {
            tracing::warn!(
                peer = %peer,
                sub = %sub,
                status = code,
                "a peer refused to close a tree subscription"
            );
        }
        Err(error) => {
            tracing::warn!(
                peer = %peer,
                sub = %sub,
                error = %format!("{error:#}"),
                "closing a peer tree subscription failed"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_failure_streak_grows_on_a_failure_and_ends_on_an_answer() {
        assert_eq!(next_failures(3, PollCycle::Failed), 4);
        assert_eq!(next_failures(u32::MAX, PollCycle::Unreadable), u32::MAX);
        assert_eq!(next_failures(5, PollCycle::Quiet), 0);
    }

    #[test]
    fn nudges_stop_when_the_connection_is_gone() {
        let nudges = PeerNudges::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        nudges.join((0, "repo".into()), tx);
        assert!(nudges.send(&["a".into(), "b".into()]));
        assert_eq!(rx.try_recv().ok(), Some(("repo".into(), "a".into())));
        assert_eq!(rx.try_recv().ok(), Some(("repo".into(), "b".into())));
        drop(rx);
        assert!(!nudges.send(&["c".into()]));
    }

    /// A peer that takes only the token `new`.
    async fn poll(headers: axum::http::HeaderMap) -> axum::response::Response {
        use axum::response::IntoResponse;
        if headers["authorization"] != "Bearer new" {
            return axum::http::StatusCode::UNAUTHORIZED.into_response();
        }
        axum::Json(serde_json::json!({ "dirty": [{ "path": "docs" }] })).into_response()
    }

    #[tokio::test]
    async fn a_poller_goes_on_with_the_new_token_of_its_peer() {
        let app = axum::Router::new().route("/api/peer/tree/poll", axum::routing::post(poll));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let mut peer = peer::PeerDescriptor {
            daemon_id: "01ARZ3NDEKTSV4RRFFQ69G5FAA".to_owned(),
            name: "peer".to_owned(),
            avatar: String::new(),
            address: "127.0.0.1".to_owned(),
            port,
            environment: "Linux".to_owned(),
            os: String::new(),
            token: "new".to_owned(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            nudge: None,
            tunnel: None,
        };
        let store = tempfile::tempdir().unwrap();
        peer::write_descriptor(store.path(), &peer).unwrap();
        peer::renew::start(store.path().to_owned());

        peer.token = "old".to_owned();
        let nudges = PeerNudges::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        nudges.join((0, "repo".into()), tx);
        let repo = PolledRepo {
            repo_ref: "repo".to_owned(),
            slug: "repo".to_owned(),
        };
        let set = PeerWatchSet::new("docs", false);
        let task = spawn_peer_tree_poller(peer, repo, "sub".to_owned(), set, nudges);
        let heard = tokio::time::timeout(Duration::from_secs(20), rx.recv()).await;
        assert_eq!(heard.unwrap(), Some(("repo".into(), "docs".into())));
        task.abort();
    }
}

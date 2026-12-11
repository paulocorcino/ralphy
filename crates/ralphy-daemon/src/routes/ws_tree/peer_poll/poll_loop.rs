//! The poll loop of one peer tree poller: post a poll, hand its dirs to the
//! browser connection, pause, and post again; and the close of the poller.

use std::time::Instant;

use super::reply::{read_poll_reply, PollReply};
use super::{
    next_poll_delay, CatchUp, PeerTreePoller, PeerWatchSet, PollCycle, PEER_POLL_DEADLINE,
    PEER_POLL_WINDOW_MS,
};
use crate::peer;

/// Hand each path to the browser connection. False once that connection is gone,
/// which ends the poller.
fn send_nudges(
    nudge_tx: &tokio::sync::mpsc::UnboundedSender<(String, String)>,
    repo_ref: &str,
    paths: Vec<String>,
) -> bool {
    paths
        .into_iter()
        .all(|path| nudge_tx.send((repo_ref.to_owned(), path)).is_ok())
}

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

/// The repo a peer poller watches: the reference the browser names it by, and
/// the slug the peer knows it by.
pub(crate) struct PolledRepo {
    pub(crate) repo_ref: String,
    pub(crate) slug: String,
}

pub(crate) fn spawn_peer_tree_poller(
    peer: peer::PeerDescriptor,
    repo: PolledRepo,
    sub: String,
    set: PeerWatchSet,
    nudge_tx: tokio::sync::mpsc::UnboundedSender<(String, String)>,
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
            if !deliver(&nudge_tx, &repo_ref, reply, &mut catch_up, &set) {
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

/// Hand the dirs of one answer to the browser connection, then the whole watch
/// set when a catch-up is owed. False once that connection is gone.
fn deliver(
    nudge_tx: &tokio::sync::mpsc::UnboundedSender<(String, String)>,
    repo_ref: &str,
    reply: PollReply,
    catch_up: &mut CatchUp,
    set: &PeerWatchSet,
) -> bool {
    let PollReply { cycle, dirty } = reply;
    if !send_nudges(nudge_tx, repo_ref, dirty) {
        return false;
    }
    // The browser re-reads each nudged dir, and that read is idempotent,
    // so a dir the peer also named in this answer costs one extra read.
    !catch_up.after(cycle) || send_nudges(nudge_tx, repo_ref, set.snapshot())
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
        let closed = peer::client::post_json(&poller.peer, "/api/peer/tree/close", &body).await;
        log_unconfirmed_close(&poller.peer.daemon_id, &poller.sub, closed);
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
    use super::*;

    #[test]
    fn the_failure_streak_grows_on_a_failure_and_ends_on_an_answer() {
        assert_eq!(next_failures(3, PollCycle::Failed), 4);
        assert_eq!(next_failures(u32::MAX, PollCycle::Unreadable), u32::MAX);
        assert_eq!(next_failures(5, PollCycle::Quiet), 0);
    }

    #[test]
    fn nudges_stop_when_the_connection_is_gone() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(send_nudges(&tx, "repo", vec!["a".into(), "b".into()]));
        assert_eq!(rx.try_recv().ok(), Some(("repo".into(), "a".into())));
        assert_eq!(rx.try_recv().ok(), Some(("repo".into(), "b".into())));
        drop(rx);
        assert!(!send_nudges(&tx, "repo", vec!["c".into()]));
    }
}

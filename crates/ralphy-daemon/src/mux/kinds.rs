//! The kinds of channel a page opens on `/ws`: the closed set, the reading of
//! a `channel.open`, and the one match that hands an open to its kind.
//!
//! A kind serves its channel in a task of its own ([`Channel::spawn`]). The
//! task gets the inner frames the page sends on the channel, sends its own
//! frames on the channel's queue, and ends the channel with
//! [`Opening::end`], which tells the page with `channel.closed`.

mod changes;
mod console;
mod containers;
mod machine;
mod peer;
mod spawn;
mod tree;

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tokio::sync::{broadcast, mpsc};
use tokio::task::AbortHandle;

use super::ChannelSender;
use crate::protocol::{self, Command, Frame};
use crate::routes::{CommandCtx, SessionHost, SocketAudit, TreeHost};
use crate::watch::WatcherManager;

/// How many inner frames from the page one channel may hold. One more ends
/// the channel with `overflow`: the socket's reader never waits on one
/// channel, so the others and the pongs are still read.
pub(super) const INBOUND_FRAMES: usize = 64;

/// The kinds of channel, a closed set (ADR-0082 amendment 2026-10-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelKind {
    Console,
    Tree,
    Runs,
    Changes,
    Spawn,
    Machine,
    Containers,
}

impl ChannelKind {
    /// The kind a `channel.open` names, or `None` for a name no kind has.
    pub(crate) fn parse(name: &str) -> Option<ChannelKind> {
        match name {
            "console" => Some(ChannelKind::Console),
            "tree" => Some(ChannelKind::Tree),
            "runs" => Some(ChannelKind::Runs),
            "changes" => Some(ChannelKind::Changes),
            "spawn" => Some(ChannelKind::Spawn),
            "machine" => Some(ChannelKind::Machine),
            "containers" => Some(ChannelKind::Containers),
            _ => None,
        }
    }

    /// The depth of the kind's writer queue, or `None` for the writer's
    /// default. A console has a queue of one frame, so that `session-end`
    /// waits behind one frame at most and goes out inside the end window.
    pub(crate) fn queue_depth(self) -> Option<usize> {
        match self {
            ChannelKind::Console => Some(console::QUEUE_FRAMES),
            ChannelKind::Tree
            | ChannelKind::Runs
            | ChannelKind::Changes
            | ChannelKind::Spawn
            | ChannelKind::Machine
            | ChannelKind::Containers => None,
        }
    }
}

/// Why the daemon ends a channel: the `reason` of its `channel.closed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseReason {
    /// A duplicate or unknown id, a kind the daemon does not know, or an open
    /// its kind cannot serve.
    Refused,
    /// The pieces the page sent join to an inner frame past the cap.
    TooLarge,
    /// The kind has finished its work.
    Done,
    /// The page sent more frames than the kind's queue holds.
    Overflow,
}

impl CloseReason {
    pub(crate) fn as_wire(self) -> &'static str {
        match self {
            CloseReason::Refused => "refused",
            CloseReason::TooLarge => "too-large",
            CloseReason::Done => "done",
            CloseReason::Overflow => "overflow",
        }
    }
}

/// The bare `channel.closed` frame that ends `channel`.
pub(crate) fn closed_frame(channel: u32, reason: CloseReason) -> Vec<u8> {
    protocol::encode(&Frame::Command(Command {
        id: 0,
        verb: "channel.closed".to_owned(),
        payload: serde_json::json!({ "channel": channel, "reason": reason.as_wire() }),
    }))
}

/// One `channel.open`, read: the id the page picked, the kind it named
/// (`None` for a name no kind has), and the whole payload.
#[derive(Debug)]
pub(crate) struct Request {
    pub(crate) channel: u32,
    pub(crate) kind: Option<ChannelKind>,
    pub(crate) payload: serde_json::Value,
}

impl Request {
    /// Read a `channel.open` payload. `None` when it names no id of 1 or
    /// more that fits a u32: there is no channel to answer then.
    pub(crate) fn parse(payload: serde_json::Value) -> Option<Request> {
        let channel = channel_id(&payload)?;
        let kind = payload
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .and_then(ChannelKind::parse);
        Some(Request {
            channel,
            kind,
            payload,
        })
    }
}

/// The channel id of a `channel.open` or `channel.close` payload: a u32 of
/// 1 or more. Channel 0 is the socket itself.
pub(crate) fn channel_id(payload: &serde_json::Value) -> Option<u32> {
    let id = payload.get("channel")?.as_u64()?;
    u32::try_from(id).ok().filter(|id| *id >= 1)
}

/// Whether an open asks for this daemon only, as a main daemon does.
fn own_only(payload: &serde_json::Value) -> bool {
    payload.get("own").and_then(serde_json::Value::as_bool) == Some(true)
}

/// What the channels of one socket share: who opened the socket and the
/// daemon state the kinds serve from.
pub(crate) struct Ctx {
    pub(crate) who: SocketAudit,
    /// Whether the request that opened the socket may carry a secret.
    pub(crate) secret_ok: bool,
    pub(crate) host: SessionHost,
    pub(crate) daemon_id: Option<String>,
    pub(crate) watchers: Arc<WatcherManager>,
    pub(crate) peer_pollers: Arc<crate::routes::PeerPollers>,
    pub(crate) run_exits: broadcast::Sender<String>,
    pub(crate) repo_facts: Arc<crate::repo_facts::RepoFactsFlight>,
    pub(crate) cloud_storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
    pub(crate) cloud_now: crate::peer::cloud_sender::SendNow,
    /// The updates of hosts that this daemon does.
    pub(crate) host_updates: Arc<crate::update_job::UpdateJobs>,
    /// The CPU and memory of this daemon's machine, read every 5 s.
    pub(crate) machine: Arc<crate::machine::Machine>,
    /// The container engines of this machine, read only for a page.
    pub(crate) containers: Arc<crate::containers::Containers>,
}

impl Ctx {
    fn tree_host(&self) -> TreeHost {
        TreeHost {
            repo_facts: Arc::clone(&self.repo_facts),
            watchers: Arc::clone(&self.watchers),
            peer_pollers: Arc::clone(&self.peer_pollers),
            registry_path: self.host.registry_path.clone(),
            peers_dir: self.host.peers_dir.clone(),
            daemon_id: self.daemon_id.clone(),
        }
    }

    fn command_ctx(&self) -> CommandCtx {
        CommandCtx {
            registry_path: self.host.registry_path.clone(),
            peers_dir: self.host.peers_dir.clone(),
            daemon_id: self.daemon_id.clone(),
            sessions: Arc::clone(&self.host.sessions),
            containers: Arc::clone(&self.containers),
            secret_ok: self.secret_ok,
            bound_port: self.host.bound_port,
            cloud_storage: self.cloud_storage.clone(),
            cloud_now: self.cloud_now.clone(),
            host_updates: Arc::clone(&self.host_updates),
        }
    }
}

/// How long a channel's end waits for its queued frames to be sent, as the
/// console bridge bounds its own end.
const END_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// One open a kind is asked to serve.
pub(crate) struct Opening {
    pub(crate) channel: u32,
    pub(crate) payload: serde_json::Value,
    /// The channel's own queue on the socket's writer.
    pub(crate) out: ChannelSender,
    /// Channel 0, where the channel's `channel.closed` goes.
    pub(crate) control: ChannelSender,
    /// Set when the page closes the channel.
    pub(crate) page_closed: PageClosed,
}

/// Whether the page closed a channel. The kind's end then sends no
/// `channel.closed`: the daemon sends one only for an end it decides.
#[derive(Clone, Debug, Default)]
pub(crate) struct PageClosed(Arc<AtomicBool>);

impl PageClosed {
    pub(crate) fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Opening {
    /// End the channel: its queue closes, and `channel.closed` with `reason`
    /// goes on channel 0 after the frames already queued on the channel, or
    /// after `END_WAIT` when the page reads nothing. A socket that is gone
    /// hears nothing.
    pub(crate) async fn end(self, reason: CloseReason) {
        let Opening {
            channel,
            payload,
            out,
            control,
            page_closed,
        } = self;
        if page_closed.is_set() {
            return;
        }
        // The writer visits channel 0 first in each turn, so a `channel.closed`
        // queued at once could leave before the channel's last frame.
        match tokio::time::timeout(END_WAIT, out.sent()).await {
            Ok(Ok(())) => {}
            Ok(Err(_closed)) => return,
            Err(_elapsed) => {
                tracing::debug!(channel, "a channel ended before its frames were sent");
            }
        }
        drop(out);
        let kind = payload.get("kind").and_then(serde_json::Value::as_str);
        tracing::debug!(channel, ?kind, reason = reason.as_wire(), "a channel ended");
        if control.send(closed_frame(channel, reason)).await.is_err() {
            // The socket is gone, and the page with it.
        }
    }
}

/// What became of a frame handed to a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Taken {
    /// The kind's queue holds it.
    Yes,
    /// The kind's queue is full.
    Full,
    /// The kind's task has ended.
    Ended,
}

/// A channel its kind serves. Dropping it stops the kind's task.
#[derive(Debug)]
pub(crate) struct Channel {
    inbound: mpsc::Sender<Vec<u8>>,
    /// `None` once [`Channel::close`] handed the stop to its bounded wait.
    task: Option<AbortHandle>,
}

/// How long a kind may run on after the page closed its channel, to read
/// the frames the page sent before the close (a console's `detach`, the
/// last keys) and end by itself (#834).
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

impl Channel {
    /// Run `serve` as the channel's task. `serve` gets the inner frames the
    /// page sends on the channel, joined, in order.
    pub(crate) fn spawn<F>(serve: impl FnOnce(mpsc::Receiver<Vec<u8>>) -> F) -> Channel
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (inbound, frames) = mpsc::channel(INBOUND_FRAMES);
        let task = tokio::spawn(serve(frames)).abort_handle();
        Channel {
            inbound,
            task: Some(task),
        }
    }

    /// The page closed the channel. The kind reads the frames queued before
    /// the close, then sees its input end and ends; a kind still running
    /// after `CLOSE_WAIT` is stopped.
    pub(crate) fn close(mut self) {
        let Some(task) = self.task.take() else {
            return;
        };
        // Dropping the channel drops the only sender of the kind's input.
        drop(self);
        tokio::spawn(async move {
            tokio::time::sleep(CLOSE_WAIT).await;
            task.abort();
        });
    }

    /// Hand one inner frame from the page to the kind; never waits.
    pub(crate) fn take(&self, inner: Vec<u8>) -> Taken {
        match self.inbound.try_send(inner) {
            Ok(()) => Taken::Yes,
            Err(mpsc::error::TrySendError::Full(_)) => Taken::Full,
            Err(mpsc::error::TrySendError::Closed(_)) => Taken::Ended,
        }
    }

    /// Whether the kind's task has ended.
    pub(crate) fn ended(&self) -> bool {
        self.inbound.is_closed()
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Hand an open to its kind. `Err` refuses it at once, with the reason for
/// its `channel.closed`.
pub(crate) fn open(kind: ChannelKind, opening: Opening, ctx: &Ctx) -> Result<Channel, CloseReason> {
    match kind {
        ChannelKind::Console => console::open(opening, ctx.host.clone(), ctx.who.clone()),
        ChannelKind::Tree => Ok(tree::open(opening, ctx.tree_host(), ctx.run_exits.clone())),
        ChannelKind::Runs => Ok(tree::open_runs(
            opening,
            ctx.tree_host(),
            ctx.run_exits.clone(),
        )),
        ChannelKind::Changes => Ok(changes::open(opening, ctx.run_exits.subscribe())),
        ChannelKind::Spawn => spawn::open(
            opening,
            ctx.command_ctx(),
            ctx.who.clone(),
            ctx.run_exits.clone(),
        ),
        ChannelKind::Machine => machine::open(opening, &ctx.machine),
        ChannelKind::Containers => containers::open(opening, ctx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On this one-thread runtime the kind's task has not run yet when the
    /// page closes the channel: it reads the frame sent before the close,
    /// then sees its input end (#834).
    #[tokio::test]
    async fn a_closed_channel_reads_the_frames_sent_before_the_close() {
        let (read_tx, read_rx) = tokio::sync::oneshot::channel();
        let channel = Channel::spawn(move |mut frames| async move {
            let mut read = Vec::new();
            while let Some(frame) = frames.recv().await {
                read.push(frame);
            }
            read_tx.send(read).unwrap();
        });
        assert_eq!(channel.take(b"detach".to_vec()), Taken::Yes);
        channel.close();
        let read = tokio::time::timeout(CLOSE_WAIT / 2, read_rx)
            .await
            .expect("the kind ends once it read its input")
            .expect("the kind is not stopped before it reads");
        assert_eq!(read, [b"detach".to_vec()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_kind_still_running_after_the_close_wait_is_stopped() {
        let (stopped_tx, stopped_rx) = tokio::sync::oneshot::channel::<()>();
        let channel = Channel::spawn(move |_frames| async move {
            // Dropped, and so sent, only when the task is stopped.
            let _stopped = stopped_tx;
            std::future::pending::<()>().await;
        });
        channel.close();
        tokio::time::sleep(CLOSE_WAIT / 2).await;
        tokio::task::yield_now().await;
        let mut stopped_rx = stopped_rx;
        assert_eq!(
            stopped_rx.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty),
            "still running within the wait"
        );
        let stopped = tokio::time::timeout(CLOSE_WAIT, stopped_rx).await;
        assert!(
            matches!(stopped, Ok(Err(_))),
            "stopped after the wait: {stopped:?}"
        );
    }

    #[test]
    fn every_kind_is_read_from_its_name() {
        // (name, kind)
        let rows = [
            ("console", Some(ChannelKind::Console)),
            ("tree", Some(ChannelKind::Tree)),
            ("runs", Some(ChannelKind::Runs)),
            ("changes", Some(ChannelKind::Changes)),
            ("spawn", Some(ChannelKind::Spawn)),
            ("machine", Some(ChannelKind::Machine)),
            ("containers", Some(ChannelKind::Containers)),
            ("Tree", None),
            ("", None),
        ];
        for (name, kind) in rows {
            assert_eq!(ChannelKind::parse(name), kind, "{name:?}");
        }
    }

    #[test]
    fn an_open_names_an_id_of_one_or_more() {
        // (case, payload, the id read)
        let rows = [
            ("one", serde_json::json!({ "channel": 1 }), Some(1)),
            (
                "max",
                serde_json::json!({ "channel": u32::MAX }),
                Some(u32::MAX),
            ),
            ("zero", serde_json::json!({ "channel": 0 }), None),
            (
                "past u32",
                serde_json::json!({ "channel": u64::from(u32::MAX) + 1 }),
                None,
            ),
            ("text", serde_json::json!({ "channel": "1" }), None),
            ("missing", serde_json::json!({}), None),
        ];
        for (case, payload, id) in rows {
            assert_eq!(channel_id(&payload), id, "{case}");
        }
    }
}

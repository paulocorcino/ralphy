//! The `logs` level: the log of one container, as `containers.log` frames and one
//! `containers.log.end`. Another container, or the same one with times, is
//! another channel. The log of a peer's container comes from that peer: [`relay`].

use std::pin::pin;
use std::sync::Arc;

use futures_util::{Stream, StreamExt as _};
use ralphy_containers::{Engine, EngineError, LogLine};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::super::{Channel, CloseReason, Ctx, Opening};
use crate::audit::Actor;
use crate::containers::{Containers, EngineKey, LogEnd, ObjectId};
use crate::mux::{ChannelSender, WriterClosed};
use crate::routes::send_command_on;

mod batch;
mod relay;

use batch::Batch;
use relay::OfPeer;

/// The payload of `containers.log.end`.
#[derive(serde::Serialize)]
struct LastFrame {
    reason: LogEnd,
}

/// The log that a page asks for.
struct Ask {
    /// The daemon of the engine; `None` for this one.
    daemon: Option<String>,
    engine: EngineKey,
    id: ObjectId,
    timestamps: bool,
    /// The lines to start with; `None` for the usual number.
    tail: Option<usize>,
}

impl Ask {
    /// The ask of an open on the daemon `own`; `None` when an ID has not the shape of
    /// one.
    fn of(payload: &Value, own: Option<&str>) -> Option<Self> {
        let text = |key: &str| payload.get(key).and_then(Value::as_str);
        let daemon = match payload.get("daemon") {
            None | Some(Value::Null) => None,
            Some(daemon) => Some(daemon.as_str()?).filter(|daemon| Some(*daemon) != own),
        };
        Some(Self {
            daemon: daemon.map(str::to_owned),
            engine: EngineKey::parse(text("engine")?)?,
            id: ObjectId::parse(text("id")?)?,
            timestamps: payload.get("timestamps").and_then(Value::as_bool) == Some(true),
            tail: payload
                .get("tail")
                .and_then(Value::as_u64)
                .and_then(|tail| usize::try_from(tail).ok()),
        })
    }
}

pub(super) fn open(opening: Opening, ctx: &Ctx) -> Result<Channel, CloseReason> {
    let ask = Ask::of(&opening.payload, ctx.daemon_id.as_deref());
    let ask = ask.ok_or(CloseReason::Refused)?;
    if let Some(daemon) = ask.daemon.clone() {
        // A machine client can be a peer, and a peer never asks another one.
        if ctx.who.actor == Actor::Bearer {
            return Err(CloseReason::Refused);
        }
        let log = OfPeer::new(ctx, daemon);
        return Ok(Channel::spawn(move |frames| async move {
            tokio::select! {
                () = log.serve(&ask, opening) => {}
                () = closed(frames) => {}
            }
        }));
    }
    let containers = Arc::clone(&ctx.containers);
    Ok(Channel::spawn(move |frames| {
        serve(frames, containers, ask, opening)
    }))
}

/// The page's close drops the follow at once, and with it the engine's stream.
async fn serve(
    frames: mpsc::Receiver<Vec<u8>>,
    containers: Arc<Containers>,
    ask: Ask,
    opening: Opening,
) {
    tokio::select! {
        sent = send_log(&containers, &ask, &opening.out) => if sent.is_err() {
            return;
        },
        () = closed(frames) => return,
    }
    opening.end(CloseReason::Done).await;
}

/// Waits for the page's close. The page sends nothing on this channel.
async fn closed(mut frames: mpsc::Receiver<Vec<u8>>) {
    while frames.recv().await.is_some() {}
}

async fn send_log(
    containers: &Containers,
    ask: &Ask,
    out: &ChannelSender,
) -> Result<(), WriterClosed> {
    let end = match containers.log_client(&ask.engine).await {
        Ok(engine) => follow(containers, &engine, ask, out).await?,
        Err(end) => end,
    };
    send_last(out, end).await
}

async fn send_last(out: &ChannelSender, reason: LogEnd) -> Result<(), WriterClosed> {
    let last = serde_json::json!(LastFrame { reason });
    send_command_on(out, 0, "containers.log.end", last).await
}

/// Sends the lines until there are no more, and says why.
async fn follow(
    containers: &Containers,
    engine: &Engine,
    ask: &Ask,
    out: &ChannelSender,
) -> Result<LogEnd, WriterClosed> {
    let mut lines = engine.follow_logs(ask.id.as_str(), ask.timestamps, ask.tail);
    let mut lost = pin!(containers.log_lost(engine));
    let mut batch = Batch::default();
    let end = loop {
        let full = tokio::select! {
            end = &mut lost => Err(end),
            full = next_frames(&mut lines, &mut batch) => full,
        };
        match full {
            Ok(full) => send(out, full).await?,
            Err(end) => break end,
        }
    };
    let rest = batch.take();
    if !rest.is_empty() {
        send(out, vec![rest]).await?;
    }
    Ok(end)
}

/// The frames that are full, or the one whose lines waited long enough.
async fn next_frames(
    lines: &mut (impl Stream<Item = Result<Vec<LogLine>, EngineError>> + Unpin),
    batch: &mut Batch,
) -> Result<Vec<Vec<LogLine>>, LogEnd> {
    tokio::select! {
        news = lines.next() => match news {
            Some(Ok(lines)) => Ok(batch.add(&lines)),
            Some(Err(error)) => Err(error.into()),
            None => Err(LogEnd::Ended),
        },
        () = until(batch.due()) => Ok(vec![batch.take()]),
    }
}

/// Waits for ever when nothing is due.
async fn until(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

/// Waits until each frame has left, so a page that reads slowly slows the stream
/// of the engine, and no line is held here for it.
async fn send(out: &ChannelSender, frames: Vec<Vec<LogLine>>) -> Result<(), WriterClosed> {
    for lines in frames {
        send_command_on(out, 0, "containers.log", lines_payload(&lines)).await?;
        out.sent().await?;
    }
    Ok(())
}

fn lines_payload(lines: &[LogLine]) -> Value {
    serde_json::json!({ "lines": lines })
}

#[cfg(test)]
mod tests {
    use ralphy_containers::LogStream;

    use super::*;
    use crate::tests::golden;

    /// The first line is of a follow with times, and the second of one without.
    #[test]
    fn the_log_frames_keep_their_shape() {
        let lines = [
            LogLine {
                stream: LogStream::Stdout,
                at: Some("2026-12-20T10:00:00.123456789Z".to_owned()),
                text: "database system is ready to accept connections".to_owned(),
            },
            LogLine {
                stream: LogStream::Stderr,
                at: None,
                text: "ERROR: relation \"carts\" does not exist".to_owned(),
            },
        ];
        let ended = LastFrame {
            reason: LogEnd::Ended,
        };
        golden::check("containers-log", lines_payload(&lines), &[]);
        golden::check("containers-log-end", serde_json::json!(ended), &[]);
    }
}

//! `host.update` and `host.update.stop` (ADR-0036, amendment of 2026-12-29): the requests to the
//! update job of this daemon. Each one gets one reply; the page reads the job.

use std::sync::Arc;

use serde_json::{json, Value};

use super::CommandCtx;
use crate::dispatch::Verb;
use crate::peer::{self, PeerDescriptor};
use crate::protocol::Command;
use crate::update_job::Refused;
use crate::wording::{failure_reply, DaemonFailure};

pub(super) async fn answer(ctx: &CommandCtx, cmd: &Command, verb: Verb) -> Option<Value> {
    let updates = &ctx.host_updates;
    let done = if verb == Verb::HostUpdateStop {
        updates
            .stop(text(cmd, "job"))
            .map(|()| json!({ "status": "ok" }))
    } else if verb != Verb::HostUpdate {
        return None;
    } else if cmd.payload.get("agree").is_some() {
        updates
            .agree(text(cmd, "agree"))
            .map(|()| json!({ "status": "ok" }))
    } else {
        let Some(host) = target(ctx, cmd).await else {
            return Some(refused(DaemonFailure::HostUpdateBadTarget));
        };
        let started = Arc::clone(updates).start(&host);
        started.map(|job| json!({ "status": "spawned", "job": job }))
    };
    Some(done.unwrap_or_else(|why| {
        refused(match why {
            Refused::Running => DaemonFailure::HostUpdateRuns,
            Refused::NotOpen => DaemonFailure::HostUpdateNotOpen,
        })
    }))
}

fn refused(why: DaemonFailure) -> Value {
    failure_reply(&why.failure(&[]))
}

fn text<'a>(cmd: &'a Command, key: &str) -> &'a str {
    let value = cmd.payload.get(key).and_then(Value::as_str);
    value.unwrap_or_default()
}

/// The one host of `hosts`, which this computer reaches over SSH.
async fn target(ctx: &CommandCtx, cmd: &Command) -> Option<PeerDescriptor> {
    let hosts = cmd.payload.get("hosts")?.as_array()?;
    let [id] = hosts.as_slice() else {
        return None;
    };
    let id = id.as_str()?.to_owned();
    let peers = ctx.peers_dir.clone();
    let known = super::super::blocking_read(move || peer::known_in(&peers)).await?;
    known
        .into_iter()
        .find(|host| host.daemon_id == id && host.tunnel.is_some())
}

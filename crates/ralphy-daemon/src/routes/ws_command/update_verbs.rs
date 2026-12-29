//! `host.update` and `host.update.stop` (ADR-0036, amendment of 2026-12-29): the requests to the
//! update job of this daemon. Each one gets one reply; the page reads the job.

use std::sync::Arc;

use serde_json::{json, Value};

use super::{store_dir, CommandCtx};
use crate::dispatch::Verb;
use crate::protocol::Command;
use crate::update_job::{Asked, Refused};
use crate::wording::{failure_reply, DaemonFailure};
use crate::{own_update, peer};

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
        let Some(asked) = asked(ctx, cmd).await else {
            return Some(no(DaemonFailure::HostUpdateBadTarget));
        };
        let started = Arc::clone(updates).start(&asked);
        started.map(|job| json!({ "status": "spawned", "job": job }))
    };
    Some(done.unwrap_or_else(|why| {
        no(match why {
            Refused::Running => DaemonFailure::HostUpdateRuns,
            Refused::NotOpen => DaemonFailure::HostUpdateNotOpen,
        })
    }))
}

fn no(why: DaemonFailure) -> Value {
    failure_reply(&why.failure(&[]))
}

fn text<'a>(cmd: &'a Command, key: &str) -> &'a str {
    let value = cmd.payload.get(key).and_then(Value::as_str);
    value.unwrap_or_default()
}

/// What `host.update` names: hosts that this computer reaches over SSH, and with `all` also this
/// computer when `this` is set and it can update from the ADE.
async fn asked(ctx: &CommandCtx, cmd: &Command) -> Option<Asked> {
    let wants = |key| cmd.payload.get(key).and_then(Value::as_bool) == Some(true);
    let (all, this_computer) = (wants("all"), wants("this"));
    let ids: Vec<String> = serde_json::from_value(cmd.payload.get("hosts")?.clone()).ok()?;
    let one = !this_computer && ids.len() == 1;
    if ids.is_empty() || !(all || one) {
        return None;
    }
    let peers = ctx.peers_dir.clone();
    super::super::blocking_read(move || {
        if this_computer && !own_update::offered_in(&store_dir(&peers)) {
            return None;
        }
        let mut known = peer::known_in(&peers);
        known.retain(|host| host.tunnel.is_some());
        let find = |id: &String| known.iter().find(|host| host.daemon_id == *id).cloned();
        let hosts = ids.iter().map(find).collect::<Option<Vec<_>>>()?;
        Some(Asked {
            hosts,
            all,
            this_computer,
        })
    })
    .await?
}

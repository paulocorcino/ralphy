//! The Engine verbs on the `spawn` channel and `POST /api/command` (ADR-0105
//! D10, D12): start, stop or restart a container of this daemon. The daemon
//! calls the engine itself, and no repo is involved.

use ralphy_containers::ContainerOperation;
use ralphy_wording::Failure;

use super::CommandCtx;
use crate::audit::Actor;
use crate::containers::{with_engine_text, NotDone, Why};
use crate::dispatch::EngineTarget;
use crate::protocol::Command;
use crate::routes::audit_layer::SocketAudit;
use crate::wording::failure_reply;
use crate::DaemonFailure;

/// The one reply to an Engine verb. Each request writes one audit line, before
/// the engine is asked.
pub(super) async fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    operation: ContainerOperation,
    who: &SocketAudit,
) -> serde_json::Value {
    // Only an operator session may change a container (ADR-0105 D12). The daemon
    // has no console token yet: ADR-0076 brings it, and its refusal here.
    if who.actor == Actor::Bearer {
        who.record_engine(cmd, None);
        return refusal(DaemonFailure::ContainersOperatorOnly);
    }
    let target = EngineTarget::of(&cmd.payload)
        .filter(|target| target.daemon.is_none() || target.daemon == ctx.daemon_id);
    let Some(EngineTarget { engine, id, .. }) = target else {
        who.record_engine(cmd, None);
        return refusal(DaemonFailure::ContainersBadTarget);
    };
    let name = ctx.containers.name_of(&id);
    let container = name.as_deref().unwrap_or(id.as_str());
    who.record_engine(cmd, Some((engine.as_str(), container)));
    match ctx.containers.operate(&engine, &id, operation).await {
        Ok(()) => serde_json::json!({ "status": "ok" }),
        Err(NotDone { why, text }) => {
            let reply = failure_reply(&not_done_failure(why));
            with_engine_text(reply, text.as_ref())
        }
    }
}

fn refusal(failure: DaemonFailure) -> serde_json::Value {
    failure_reply(&failure.failure(&[]))
}

/// Why an operation was not done, in the words of the catalog.
pub(crate) fn not_done_failure(why: Why) -> Failure {
    let plain = |failure: DaemonFailure| failure.failure(&[]);
    match why {
        Why::Off => plain(DaemonFailure::ContainersOff),
        Why::NoEngine => plain(DaemonFailure::ContainersNoEngine),
        Why::NoContainer => plain(DaemonFailure::ContainersNoContainer),
        Why::PortInUse => plain(DaemonFailure::ContainersPortInUse),
        Why::TimedOut => plain(DaemonFailure::ContainersEngineLate),
        Why::NotReachable => plain(DaemonFailure::ContainersEngineNotReachable),
        Why::Refused(status) => {
            let status = status.to_string();
            DaemonFailure::ContainersEngineRefused.failure(&[("status", &status)])
        }
    }
}

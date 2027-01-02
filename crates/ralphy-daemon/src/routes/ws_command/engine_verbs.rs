//! The Engine verbs on the `spawn` channel and `POST /api/command` (ADR-0105
//! D10, D12): start, stop, restart or remove a container, show its values, or measure
//! the volumes of an engine. The daemon calls its own engine itself, and no repo is involved.
//! The verb for an engine of a peer is relayed to that peer, which never routes it again
//! (D11).

use ralphy_containers::{RemovalReport, RemovalTarget};
use ralphy_wording::Failure;

use super::CommandCtx;
use crate::audit::Actor;
use crate::containers::{with_engine_text, Containers, NotDone, ObjectId, TargetKind, Why};
use crate::dispatch::{EngineAction, EngineTarget, EngineTask, RemovalAct};
use crate::peer::client::{self, ForPage, NoReply, SelfRef};
use crate::peer::read_peer_store;
use crate::protocol::Command;
use crate::routes::audit_layer::{EngineNamed, SocketAudit};
use crate::wording::failure_reply;
use crate::DaemonFailure;

/// The one reply to an Engine verb of a page. Each request writes one audit line: here,
/// before the engine is asked, or on the peer that gets it.
pub(super) async fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    action: EngineAction,
    who: &SocketAudit,
) -> serde_json::Value {
    // Only an operator session may change a container (ADR-0105 D12). The daemon
    // has no console token yet: ADR-0076 brings it, and its refusal here.
    if who.actor == Actor::Bearer {
        return not_served(cmd, who, DaemonFailure::ContainersOperatorOnly);
    }
    if let Some(failure) = in_clear(action, ctx.secret_ok) {
        return not_served(cmd, who, failure);
    }
    let Some(target) = EngineTarget::of(action, &cmd.payload) else {
        return not_served(cmd, who, DaemonFailure::ContainersBadTarget);
    };
    match &target.daemon {
        Some(daemon) if Some(daemon) != ctx.daemon_id.as_ref() => {
            on_peer(ctx, cmd, (daemon, &target), who).await
        }
        Some(_) | None => here(&ctx.containers, cmd, &target, who).await,
    }
}

/// Why `action` may not run on this connection: its reply would carry a secret where one
/// may not go. Each daemon of a relay asks this of the request that it got.
fn in_clear(action: EngineAction, secret_ok: bool) -> Option<DaemonFailure> {
    match action {
        EngineAction::Reveal if !secret_ok => Some(DaemonFailure::VaultSecretInClear),
        EngineAction::Reveal
        | EngineAction::Operate(_)
        | EngineAction::VolumeSizes
        | EngineAction::Remove(_)
        | EngineAction::Removal(_) => None,
    }
}

/// The one reply to an Engine verb that another daemon relayed to this one, whose ID is
/// `own`. A verb that names another daemon is refused: a peer never relays.
pub(crate) async fn answer_a_relay(
    (containers, own): (&Containers, Option<&str>),
    cmd: &Command,
    action: EngineAction,
    (who, secret_ok): (&SocketAudit, bool),
) -> serde_json::Value {
    if !who.is_operator() {
        return not_served(cmd, who, DaemonFailure::ContainersOperatorOnly);
    }
    if let Some(failure) = in_clear(action, secret_ok) {
        return not_served(cmd, who, failure);
    }
    let target = EngineTarget::of(action, &cmd.payload);
    let target = target.filter(|target| target.daemon.is_none() || target.daemon.as_deref() == own);
    match target {
        Some(target) => here(containers, cmd, &target, who).await,
        None => not_served(cmd, who, DaemonFailure::ContainersBadTarget),
    }
}

/// What the audit line says: the engine, what the verb is of, and what a removal takes.
fn audited(containers: &Containers, target: &EngineTarget) -> EngineNamed {
    let engine = target.engine.as_str();
    let named = EngineNamed::new(engine, &target_name(containers, &target.task));
    match &target.task {
        EngineTask::Remove(of, items) => {
            let several = match of {
                RemovalTarget::Containers(ids) if ids.len() > 1 => ids
                    .iter()
                    .map(|id| container_name(containers, id))
                    .collect(),
                RemovalTarget::Containers(_)
                | RemovalTarget::Container(_)
                | RemovalTarget::Project(_)
                | RemovalTarget::Image(_)
                | RemovalTarget::Volumes(_)
                | RemovalTarget::Networks(_) => Vec::new(),
            };
            named.removing(of, items).with_containers(&several)
        }
        EngineTask::Operate(..)
        | EngineTask::Reveal(_)
        | EngineTask::VolumeSizes
        | EngineTask::Removal(..) => named,
    }
}

/// The name that the last list gave to the container `id`, or that ID.
fn container_name(containers: &Containers, id: &str) -> String {
    let name = ObjectId::parse(id).and_then(|id| containers.name_of(&id));
    name.unwrap_or_else(|| id.to_owned())
}

/// A container, by its name when the last list had it, a compose project, the ID of an
/// image, or all volumes. The page says which tags an image has, so none is its name here.
fn target_name(containers: &Containers, task: &EngineTask) -> String {
    match task {
        EngineTask::Operate(_, id) | EngineTask::Reveal(id) => {
            container_name(containers, id.as_str())
        }
        EngineTask::Remove(target, _) => match target {
            RemovalTarget::Container(id) => container_name(containers, id),
            RemovalTarget::Containers(ids) => match ids.as_slice() {
                [id] => container_name(containers, id),
                ids => format!("{} containers", ids.len()),
            },
            RemovalTarget::Volumes(names) => one_or_count(names, "volumes"),
            RemovalTarget::Networks(ids) => one_or_count(ids, "networks"),
            RemovalTarget::Project(name) | RemovalTarget::Image(name) => name.clone(),
        },
        EngineTask::VolumeSizes => "volumes".to_owned(),
        EngineTask::Removal(_, number) => number.clone(),
    }
}

/// The one name of `names`, or how many `kind` they are.
fn one_or_count(names: &[String], kind: &str) -> String {
    match names {
        [name] => name.clone(),
        names => format!("{} {kind}", names.len()),
    }
}

/// The reply of a removal: the report of the engine as it is.
#[derive(serde::Serialize)]
struct Removal {
    status: &'static str,
    #[serde(flatten)]
    report: RemovalReport,
}

async fn here(
    containers: &Containers,
    cmd: &Command,
    target: &EngineTarget,
    who: &SocketAudit,
) -> serde_json::Value {
    who.record_engine(cmd, Some(audited(containers, target)));
    let EngineTarget { engine, task, .. } = target;
    let done = match task {
        EngineTask::Operate(operation, id) => {
            let done = containers.operate(engine, id, *operation).await;
            done.map(|()| serde_json::json!({ "status": "ok" }))
        }
        EngineTask::Reveal(id) => {
            let values = containers.reveal(engine, id).await;
            values.map(|values| serde_json::json!({ "status": "ok", "values": values }))
        }
        EngineTask::VolumeSizes => {
            let sizes = containers.volume_sizes(engine).await;
            sizes.map(|sizes| serde_json::json!({ "status": "ok", "sizes": sizes }))
        }
        EngineTask::Remove(target, items) if TargetKind::of(target).is_owned() => {
            let number = containers.begin_removal(engine, target, items).await;
            number.map(|number| serde_json::json!({ "status": "ok", "started": number }))
        }
        EngineTask::Removal(act, number) => {
            match act {
                RemovalAct::Cancel => containers.cancel_removal(engine, number),
                RemovalAct::Close => containers.close_removal(engine, number),
            }
            Ok(serde_json::json!({ "status": "ok" }))
        }
        EngineTask::Remove(target, items) => {
            let report = containers.remove(engine, target, items).await;
            report.map(|report| {
                serde_json::json!(Removal {
                    status: "ok",
                    report
                })
            })
        }
    };
    match done {
        Ok(reply) => reply,
        Err(NotDone {
            why,
            text,
            left_stopped,
            container,
        }) => {
            let reply = with_engine_text(failure_reply(&not_done_failure(why)), text.as_ref());
            with_container(left_stopped_in(reply, left_stopped), container)
        }
    }
}

/// `reply` of a restart that failed, with the fact that the container is stopped now.
fn left_stopped_in(mut reply: serde_json::Value, left_stopped: bool) -> serde_json::Value {
    if let Some(fields) = reply.as_object_mut().filter(|_| left_stopped) {
        fields.insert("left_stopped".to_owned(), true.into());
    }
    reply
}

/// `reply` of a removal that failed, with the container that could not be read.
fn with_container(mut reply: serde_json::Value, container: Option<String>) -> serde_json::Value {
    if let (Some(fields), Some(name)) = (reply.as_object_mut(), container) {
        fields.insert("container".to_owned(), name.into());
    }
    reply
}

/// Relays the verb to the peer `daemon`, which writes the audit line. The only line here
/// is that of a verb that the peer did not get.
async fn on_peer(
    ctx: &CommandCtx,
    cmd: &Command,
    (daemon, target): (&str, &EngineTarget),
    who: &SocketAudit,
) -> serde_json::Value {
    let (peers, _rejected) = read_peer_store(ctx.peers_dir.clone()).await;
    let Some(peer) = peers.iter().find(|peer| peer.daemon_id == daemon) else {
        return not_served(cmd, who, DaemonFailure::ContainersBadTarget);
    };
    let mut relayed = cmd.clone();
    if let Some(fields) = relayed.payload.as_object_mut() {
        fields.remove("daemon");
    }
    let own = ctx.daemon_id.as_deref().unwrap_or_default();
    let me = SelfRef {
        port: ctx.bound_port,
        daemon_id: own,
    };
    match client::operate(peer, me, &relayed, &ForPage::new(who.device, own)).await {
        Ok(reply) => reply,
        Err(NoReply::NotSent(why)) => {
            who.record_not_sent(cmd, audited(&ctx.containers, target), daemon);
            failure_reply(&DaemonFailure::ContainersNotSent.failure(&[("why", &why)]))
        }
        Err(NoReply::Unknown) => {
            let peer = [("env", peer.environment.as_str())];
            failure_reply(&DaemonFailure::ContainersResultUnknown.failure(&peer))
        }
    }
}

/// Records a verb that names no container it may change, and refuses it.
fn not_served(cmd: &Command, who: &SocketAudit, failure: DaemonFailure) -> serde_json::Value {
    who.record_engine(cmd, None);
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
        Why::NothingSent => plain(DaemonFailure::ContainersNothingSent),
        Why::RemovalRuns => plain(DaemonFailure::ContainersRemovalRuns),
        Why::NotReachable => plain(DaemonFailure::ContainersEngineNotReachable),
        Why::ProgramFailed => plain(DaemonFailure::ContainersProgramFailed),
        Why::RemovedAtStop => plain(DaemonFailure::ContainersRemovedAtStop),
        Why::RemovalUnknown => plain(DaemonFailure::ContainersRemovalUnknown),
        Why::Ending => plain(DaemonFailure::ContainersDaemonStops),
        Why::Refused(status) => {
            let status = status.to_string();
            DaemonFailure::ContainersEngineRefused.failure(&[("status", &status)])
        }
    }
}

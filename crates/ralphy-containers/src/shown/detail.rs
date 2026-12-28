//! The detail of one container: its inspect document, field by field.

use std::collections::HashMap;
use std::time::Duration;

use bollard::models::{
    ContainerConfig, ContainerInspectResponse, ContainerState as Reported,
    ContainerSummaryStateEnum, HostConfig, MountPoint, PortBinding, PortMap, RestartPolicyNameEnum,
};
use serde::Serialize;

use super::removal::is_removed_when_it_stops;
use super::size::Room;
use super::windows_ports::on_the_host;
use super::{command, compose, state, Command, ComposeProject, ContainerState, Masked};
use super::{Port, Protocol};
use crate::EngineKind;

mod health;

pub use health::{ContainerHealth, HealthResult, HealthStatus};

/// What may be shown of one container. A value that may not is a [`Masked`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerDetail {
    pub id: String,
    pub name: Option<String>,
    pub image: Option<String>,
    pub command: Option<Command>,
    pub state: ContainerState,
    /// Of a container that ended.
    pub exit_code: Option<i64>,
    /// In seconds since the Unix epoch, as the two after it.
    pub created: Option<i64>,
    pub started: Option<i64>,
    pub finished: Option<i64>,
    /// `None` for a container with no health check.
    pub health: Option<ContainerHealth>,
    pub restart: Option<Restart>,
    /// The container is gone once it stops.
    pub auto_remove: bool,
    pub limits: ResourceLimits,
    pub compose: Option<ComposeProject>,
    pub ports: Vec<Port>,
    pub networks: Vec<String>,
    pub mounts: Vec<Mount>,
    pub environment: Vec<Variable>,
    pub labels: Vec<Label>,
    /// Items of the lists are left out, to stay under the size limit.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Restart {
    pub policy: RestartPolicy,
    /// The most restarts after a failure, when the policy has a limit.
    pub retries: Option<i64>,
    /// How often the engine started the container again.
    pub count: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    No,
    Always,
    UnlessStopped,
    OnFailure,
}

/// The limits that the operator set; `None` is no limit.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ResourceLimits {
    pub cpus: Option<f64>,
    /// In bytes.
    pub memory: Option<u64>,
    pub pids: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mount {
    /// `bind`, `volume` and the other words of the engine.
    pub kind: Option<String>,
    /// The name of a volume.
    pub name: Option<String>,
    pub source: Option<Masked>,
    pub destination: Option<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Variable {
    pub name: String,
    pub value: Option<Masked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Label {
    pub key: String,
    pub value: Masked,
}

/// The detail in `inspected`, in at most `most` bytes of JSON.
pub(crate) fn container_detail(
    kind: EngineKind,
    inspected: ContainerInspectResponse,
    most: usize,
) -> ContainerDetail {
    let auto_remove = is_removed_when_it_stops(kind, &inspected) == Some(true);
    let config = inspected.config.unwrap_or_default();
    let host = inspected.host_config.unwrap_or_default();
    let network = inspected.network_settings.unwrap_or_default();
    let reported = inspected.state.unwrap_or_default();
    let labels = config.labels.clone().unwrap_or_default();
    let state = state_of(&reported);
    let ended = matches!(
        state,
        ContainerState::Exited | ContainerState::Dead | ContainerState::Stopped
    );
    let detail = ContainerDetail {
        id: inspected.id.unwrap_or_default(),
        name: inspected.name.as_deref().map(plain_name),
        command: program(inspected.path.as_deref(), inspected.args.as_deref()),
        state,
        exit_code: reported.exit_code.filter(|_| ended),
        created: inspected.created.as_deref().and_then(seconds),
        started: reported.started_at.as_deref().and_then(seconds),
        finished: reported.finished_at.as_deref().and_then(seconds),
        health: health::health(config.healthcheck.as_ref(), reported.health.as_ref()),
        restart: restart(&host, inspected.restart_count),
        auto_remove,
        limits: limits(&host),
        compose: compose(&labels),
        ports: on_the_host(kind, ports(network.ports, host.port_bindings), &labels),
        networks: sorted(network.networks.unwrap_or_default().into_keys()),
        mounts: inspected
            .mounts
            .unwrap_or_default()
            .into_iter()
            .map(mount)
            .collect(),
        environment: environment(&config),
        labels: marked(&labels),
        image: config.image,
        truncated: false,
    };
    cut(detail, most)
}

/// `detail` in at most `most` bytes of JSON. Whole items leave the ends of the
/// lists; the longest lists come last, so they lose the most.
fn cut(mut detail: ContainerDetail, most: usize) -> ContainerDetail {
    let lists = (
        std::mem::take(&mut detail.ports),
        std::mem::take(&mut detail.networks),
        std::mem::take(&mut detail.mounts),
        std::mem::take(&mut detail.environment),
        std::mem::take(&mut detail.labels),
    );
    let mut room = Room::around(&detail, most);
    detail.ports = room.keep(lists.0);
    detail.networks = room.keep(lists.1);
    detail.mounts = room.keep(lists.2);
    detail.environment = room.keep(lists.3);
    detail.labels = room.keep(lists.4);
    detail.truncated = room.is_cut();
    detail
}

/// The engine writes a slash before the name.
fn plain_name(name: &str) -> String {
    name.trim_start_matches('/').to_owned()
}

/// Both answers of the engine use the same words, in two types of the client.
fn state_of(reported: &Reported) -> ContainerState {
    let word = reported.status.as_ref().map(ToString::to_string);
    let known = word.and_then(|word| word.parse::<ContainerSummaryStateEnum>().ok());
    state(known)
}

/// An engine for Windows containers may give the whole command line as the path,
/// so only the first word of it is the program.
fn program(path: Option<&str>, arguments: Option<&[String]>) -> Option<Command> {
    let command = command(path?)?;
    let rest = arguments.filter(|rest| !rest.is_empty()).map(Masked::hide);
    Some(Command {
        arguments: command.arguments.or(rest),
        ..command
    })
}

/// `None` for the year 1, which is how the engine writes "never".
pub(super) fn seconds(time: &str) -> Option<i64> {
    let time: jiff::Timestamp = time.parse().ok()?;
    Some(time.as_second()).filter(|at| *at > 0)
}

fn restart(host: &HostConfig, count: Option<i64>) -> Option<Restart> {
    let set = host.restart_policy.as_ref()?;
    let policy = match set.name? {
        RestartPolicyNameEnum::EMPTY | RestartPolicyNameEnum::NO => RestartPolicy::No,
        RestartPolicyNameEnum::ALWAYS => RestartPolicy::Always,
        RestartPolicyNameEnum::UNLESS_STOPPED => RestartPolicy::UnlessStopped,
        RestartPolicyNameEnum::ON_FAILURE => RestartPolicy::OnFailure,
    };
    Some(Restart {
        policy,
        retries: set.maximum_retry_count.filter(|most| *most > 0),
        count,
    })
}

fn limits(host: &HostConfig) -> ResourceLimits {
    ResourceLimits {
        cpus: cpus(host),
        memory: set(host.memory),
        pids: set(host.pids_limit),
    }
}

/// Zero, or less, is no limit.
fn set(limit: Option<i64>) -> Option<u64> {
    let limit = limit.and_then(|limit| u64::try_from(limit).ok());
    limit.filter(|limit| *limit > 0)
}

/// `--cpus` sets the first field of Docker, and the quota of Podman 3.4.
fn cpus(host: &HostConfig) -> Option<f64> {
    if let Some(nanos) = set(host.nano_cpus) {
        return Some(Duration::from_nanos(nanos).as_secs_f64());
    }
    let (quota, period) = (set(host.cpu_quota)?, set(host.cpu_period)?);
    let of = |micros| Duration::from_micros(micros).as_secs_f64();
    Some(of(quota) / of(period))
}

/// The ports now, or for a container that does not run the ones it will publish.
pub(super) fn ports(now: Option<PortMap>, configured: Option<PortMap>) -> Vec<Port> {
    let now = now.filter(|ports| !ports.is_empty());
    let map = now.or(configured).unwrap_or_default();
    let mut ports: Vec<Port> = map
        .into_iter()
        .filter_map(|(key, bindings)| published(&key, &bindings.unwrap_or_default()))
        .flatten()
        .collect();
    ports.sort_by(|a, b| {
        let order = |port: &Port| {
            (
                port.private,
                port.protocol == Some(Protocol::Udp),
                port.public,
            )
        };
        order(a).cmp(&order(b)).then_with(|| a.ip.cmp(&b.ip))
    });
    ports
}

/// The rows of one port of the container, whose key is such as `5432/tcp`.
fn published(key: &str, bindings: &[PortBinding]) -> Option<Vec<Port>> {
    let (number, protocol) = key.split_once('/').unwrap_or((key, "tcp"));
    let inside = Port {
        private: number.parse().ok()?,
        public: None,
        ip: None,
        chosen_by_windows: false,
        protocol: match protocol {
            "tcp" => Some(Protocol::Tcp),
            "udp" => Some(Protocol::Udp),
            "sctp" => Some(Protocol::Sctp),
            _ => None,
        },
    };
    if bindings.is_empty() {
        return Some(vec![inside]);
    }
    let row = |binding: &PortBinding| Port {
        public: binding
            .host_port
            .as_ref()
            .and_then(|port| port.parse().ok()),
        ip: binding.host_ip.clone().filter(|ip| !ip.is_empty()),
        ..inside.clone()
    };
    Some(bindings.iter().map(row).collect())
}

fn mount(point: MountPoint) -> Mount {
    let given = |text: Option<String>| text.filter(|text| !text.is_empty());
    let kind = given(point.typ);
    let is_volume = kind.as_deref() == Some("volume");
    Mount {
        name: given(point.name).filter(|_| is_volume),
        source: given(point.source).as_deref().map(Masked::hide),
        destination: point.destination,
        read_only: point.rw == Some(false),
        kind,
    }
}

fn environment(config: &ContainerConfig) -> Vec<Variable> {
    let entries = config.env.iter().flatten();
    let variable = |entry: &String| match entry.split_once('=') {
        Some((name, value)) => Variable {
            name: name.to_owned(),
            value: Some(Masked::hide(value)),
        },
        None => Variable {
            name: entry.clone(),
            value: None,
        },
    };
    entries.map(variable).collect()
}

pub(super) fn marked(labels: &HashMap<String, String>) -> Vec<Label> {
    let mut labels: Vec<Label> = labels
        .iter()
        .map(|(key, value)| Label {
            key: key.clone(),
            value: Masked::hide(value),
        })
        .collect();
    labels.sort_by(|a, b| a.key.cmp(&b.key));
    labels
}

pub(super) fn sorted(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

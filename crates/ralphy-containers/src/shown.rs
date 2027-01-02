//! The fields that may be shown (ADR-0105 D17). Every answer is built here,
//! field by field, so a field that a new `bollard` adds stays out until a line
//! of this module names it.

use std::collections::{BTreeSet, HashMap};

use bollard::models::{
    ContainerSummary, ContainerSummaryStateEnum, PortSummary, PortSummaryTypeEnum, SystemInfo,
    SystemInfoCgroupDriverEnum,
};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::EngineKind;

mod detail;
mod load;
mod objects;
pub(crate) mod origin;
mod removal;
mod size;
mod values;
mod windows_ports;
mod wsl_label;

pub(crate) use detail::container_detail;
pub use detail::{
    ContainerDetail, ContainerHealth, HealthResult, HealthStatus, Label, Mount, ResourceLimits,
    Restart, RestartPolicy, Variable,
};
pub(crate) use load::container_load;
pub use load::{ContainerLoad, LoadSample};
pub(crate) use objects::{
    built_images, image_detail, images, is_built_in, network_detail, networks, plain_id,
    volume_detail, volumes, Used, NO_TAG,
};
pub use objects::{
    EngineImage, EngineNetwork, EngineVolume, ImageDetail, NamedImage, NetworkDetail,
    NetworkMember, ObjectDetail, ObjectKind, Objects, UsingContainer, VolumeDetail, VolumeMount,
    VolumeSize,
};
pub use origin::{
    Change, ChangeKind, ContainerNetwork, ContainerOrigin, LabelPaths, Layer, Neighbor,
    RebuiltDockerfile, RebuiltLine, RunShell,
};
pub(crate) use removal::is_removed_when_it_stops;
pub(crate) use values::container_values;
pub use values::{ContainerValues, RevealedLabel, RevealedMount, RevealedVariable, SecretText};

pub(crate) const COMPOSE_PROJECT: &str = "com.docker.compose.project";
const COMPOSE_SERVICE: &str = "com.docker.compose.service";
pub(crate) const COMPOSE_FOLDER: &str = "com.docker.compose.project.working_dir";
/// What a text has in the place of a value that may not be shown.
const MARK: &str = "•••";

/// A value that exists and may not be shown. It is written as
/// `{"masked": true}`, which no real value of an answer can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Masked(());

impl Masked {
    /// Drops the value: the mark has no way back to it.
    fn hide<T: ?Sized>(_value: &T) -> Self {
        Self(())
    }
}

impl Serialize for Masked {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut mark = serializer.serialize_struct("Masked", 1)?;
        mark.serialize_field("masked", &true)?;
        mark.end()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineFacts {
    /// The same on every endpoint that leads to this engine.
    pub id: Option<String>,
    pub kind: EngineKind,
    pub version: Option<String>,
    /// The version of `wslc`, for WSL containers: the engine says only its own.
    pub program_version: Option<String>,
    pub cpus: Option<u32>,
    /// In bytes.
    pub memory: Option<u64>,
    /// The load that the engine reports does not describe its containers.
    pub limited: bool,
    /// Whether the engine runs on the machine of this process, and is not one of
    /// another host that is only reached from here.
    pub runs_here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerList {
    pub containers: Vec<EngineContainer>,
    /// The containers over the limit of one answer.
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineContainer {
    pub id: String,
    pub name: Option<String>,
    pub image: Option<String>,
    pub command: Option<Command>,
    pub state: ContainerState,
    /// The state in the words of the engine, such as `Up 3 hours (healthy)`.
    pub status: Option<String>,
    /// In seconds since the Unix epoch.
    pub created: Option<i64>,
    pub ports: Vec<Port>,
    pub networks: BTreeSet<String>,
    pub compose: Option<ComposeProject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Command {
    pub program: String,
    pub arguments: Option<Masked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComposeProject {
    pub project: String,
    pub service: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerState {
    Created,
    Running,
    Paused,
    Restarting,
    Exited,
    Removing,
    Dead,
    Stopping,
    Stopped,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Port {
    pub private: u16,
    /// The port of the host, when the port is published and the port is known.
    pub public: Option<u16>,
    /// The address of the host it is published on.
    pub ip: Option<String>,
    pub protocol: Option<Protocol>,
    /// Windows chose the port of the host, and no one says which one it is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chosen_by_windows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
    Sctp,
}

pub(crate) fn facts(kind: EngineKind, info: SystemInfo) -> EngineFacts {
    // The stats of Podman with this manager are not those of the container (D7).
    let limited = kind == EngineKind::Podman
        && info.cgroup_driver == Some(SystemInfoCgroupDriverEnum::CGROUPFS);
    let runs_here = runs_here(info.operating_system.as_deref(), cfg!(target_os = "linux"));
    let id = match kind {
        EngineKind::Podman => podman_id(&info),
        EngineKind::DockerLinux | EngineKind::DockerWindows | EngineKind::WslContainers => info.id,
    };
    EngineFacts {
        id,
        kind,
        version: info.server_version,
        program_version: None,
        cpus: info.ncpu.and_then(|count| u32::try_from(count).ok()),
        memory: info.mem_total.and_then(|bytes| u64::try_from(bytes).ok()),
        limited,
        runs_here,
    }
}

/// Docker Desktop gives a WSL distro a socket to the engine of Windows, and that
/// engine says "Docker Desktop" on both sides, and 28.1.1 can add
/// "(containerized)" (ADR-0105 D9).
fn runs_here(system: Option<&str>, on_linux: bool) -> bool {
    !(on_linux && system.is_some_and(|name| name.starts_with("Docker Desktop")))
}

/// Podman makes a new ID for each call (measured on 3.4.4), so its ID is a hash
/// of the two facts that stay: the name of its machine and its data folder.
fn podman_id(info: &SystemInfo) -> Option<String> {
    let (name, folder) = (info.name.as_ref()?, info.docker_root_dir.as_ref()?);
    let hash = Sha256::digest(format!("{name}\0{folder}"));
    Some(format!("podman-{hash:x}"))
}

pub(crate) fn container(kind: EngineKind, listed: ContainerSummary) -> EngineContainer {
    let networks = listed
        .network_settings
        .and_then(|settings| settings.networks);
    let labels = listed.labels.unwrap_or_default();
    let ports = listed.ports.unwrap_or_default().into_iter().map(port);
    EngineContainer {
        id: listed.id.unwrap_or_default(),
        name: listed.names.and_then(|names| own_name(&names)),
        image: listed.image,
        command: listed.command.as_deref().and_then(command),
        state: state(listed.state),
        status: listed.status,
        created: listed.created,
        ports: windows_ports::on_the_host(kind, ports.collect(), &labels),
        networks: networks.unwrap_or_default().into_keys().collect(),
        compose: compose(&labels),
    }
}

/// The name without its first slash. A name with a second one is the alias that
/// a link gave it in another container.
pub(crate) fn own_name(names: &[String]) -> Option<String> {
    let mut plain = names.iter().map(|name| name.trim_start_matches('/'));
    plain.find(|name| !name.contains('/')).map(str::to_owned)
}

/// The engine joins the program and its arguments with spaces.
fn command(line: &str) -> Option<Command> {
    let (program, rest) = first_program(line)?;
    let arguments = Some(rest).filter(|rest| !rest.is_empty());
    Some(Command {
        program: program.to_owned(),
        arguments: arguments.map(Masked::hide),
    })
}

/// The program of a command line, and the rest of the line.
fn first_program(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let (program, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    (!program.is_empty()).then(|| (program, rest.trim_start()))
}

fn compose(labels: &HashMap<String, String>) -> Option<ComposeProject> {
    Some(ComposeProject {
        project: labels.get(COMPOSE_PROJECT)?.clone(),
        service: labels.get(COMPOSE_SERVICE).cloned(),
    })
}

fn port(listed: PortSummary) -> Port {
    Port {
        private: listed.private_port,
        public: listed.public_port,
        ip: listed.ip,
        protocol: listed.typ.and_then(protocol),
        chosen_by_windows: false,
    }
}

fn protocol(reported: PortSummaryTypeEnum) -> Option<Protocol> {
    match reported {
        PortSummaryTypeEnum::EMPTY => None,
        PortSummaryTypeEnum::TCP => Some(Protocol::Tcp),
        PortSummaryTypeEnum::UDP => Some(Protocol::Udp),
        PortSummaryTypeEnum::SCTP => Some(Protocol::Sctp),
    }
}

pub(crate) fn state(reported: Option<ContainerSummaryStateEnum>) -> ContainerState {
    use ContainerSummaryStateEnum as Reported;
    match reported {
        Some(Reported::CREATED) => ContainerState::Created,
        Some(Reported::RUNNING) => ContainerState::Running,
        Some(Reported::PAUSED) => ContainerState::Paused,
        Some(Reported::RESTARTING) => ContainerState::Restarting,
        Some(Reported::EXITED) => ContainerState::Exited,
        Some(Reported::REMOVING) => ContainerState::Removing,
        Some(Reported::DEAD) => ContainerState::Dead,
        Some(Reported::STOPPING) => ContainerState::Stopping,
        Some(Reported::STOPPED) => ContainerState::Stopped,
        Some(Reported::EMPTY) | None => ContainerState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::runs_here;

    #[test]
    fn docker_desktop_does_not_run_where_linux_reaches_it() {
        let rows = [
            (Some("Docker Desktop"), true, false),
            (Some("Docker Desktop (containerized)"), true, false),
            (Some("Docker Desktop"), false, true),
            (Some("Ubuntu 24.04.1 LTS"), true, true),
            (None, true, true),
        ];
        for (system, on_linux, wanted) in rows {
            assert_eq!(runs_here(system, on_linux), wanted, "{system:?} {on_linux}");
        }
    }
}

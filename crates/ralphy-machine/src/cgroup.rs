//! The engine container or the systemd unit of a process, from the text of
//! `/proc/<pid>/cgroup` (ADR-0107 D4). The parser is a pure function, compiled
//! everywhere; only the read of the file is Linux code.

use crate::Known;

/// The digits of the short id that names an engine container (ADR-0105).
const SHORT_ID: usize = 12;

/// The hex digits of a full container id in a cgroup path.
const FULL_ID: usize = 64;

/// The container engine whose word is in the cgroup path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Docker,
    Containerd,
    Podman,
}

impl Engine {
    /// The word that names the engine to a person.
    pub fn word(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Containerd => "containerd",
            Self::Podman => "podman",
        }
    }
}

/// An engine container, by its engine and its short id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub engine: Engine,
    /// The first 12 hex digits of the container id.
    pub id: String,
}

/// What holds a process, by its cgroup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Container(Container),
    /// A systemd service unit, such as `cron.service`.
    Unit(String),
}

/// The holder a cgroup text names: an engine container on any line wins, else
/// the deepest `.service` unit of a path; `None` when it names neither.
pub fn holder(text: &str) -> Option<Holder> {
    let paths: Vec<&str> = text.lines().filter_map(path_of_line).collect();
    if let Some(container) = paths.iter().find_map(|path| container_in(path)) {
        return Some(Holder::Container(container));
    }
    paths
        .iter()
        .find_map(|path| unit_in(path))
        .map(|unit| Holder::Unit(unit.to_owned()))
}

/// The path of one `hierarchy-ID:controller-list:cgroup-path` line (cgroups(7)).
fn path_of_line(line: &str) -> Option<&str> {
    line.splitn(3, ':')
        .nth(2)
        .filter(|path| path.starts_with('/'))
}

/// The engine container a path names, from its deepest segment that names one.
fn container_in(path: &str) -> Option<Container> {
    let segments: Vec<&str> = path.split('/').collect();
    segments.iter().enumerate().rev().find_map(|(at, segment)| {
        let parent = at.checked_sub(1).and_then(|before| segments.get(before));
        container_segment(segment, parent.copied())
    })
}

/// The container of one path segment: `docker-<id>.scope`, `cri-containerd-<id>.scope`
/// or `libpod-<id>.scope` (systemd driver), or `<id>` under `docker` or `libpod_parent`.
fn container_segment(segment: &str, parent: Option<&str>) -> Option<Container> {
    let scoped = segment.strip_suffix(".scope").unwrap_or(segment);
    let prefixed = [
        ("docker-", Engine::Docker),
        ("cri-containerd-", Engine::Containerd),
        ("libpod-", Engine::Podman),
    ];
    let named = prefixed
        .into_iter()
        .find_map(|(prefix, engine)| scoped.strip_prefix(prefix).map(|id| (engine, id)));
    let (engine, id) = named.or(match parent {
        Some("docker") => Some((Engine::Docker, segment)),
        Some("libpod_parent") => Some((Engine::Podman, segment)),
        _ => None,
    })?;
    let is_id = id.len() == FULL_ID && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_id.then(|| Container {
        engine,
        id: id.get(..SHORT_ID).unwrap_or(id).to_owned(),
    })
}

/// The deepest systemd service unit of a path.
fn unit_in(path: &str) -> Option<&str> {
    path.split('/')
        .rev()
        .find(|segment| segment.len() > ".service".len() && segment.ends_with(".service"))
}

/// The holder of process `pid` now; `None` when its cgroup names none.
pub fn read(pid: u32) -> Known<Option<Holder>> {
    native::read(pid)
}

#[cfg(target_os = "linux")]
mod native {
    use super::Holder;
    use crate::{Known, Unknown};

    pub(super) fn read(pid: u32) -> Known<Option<Holder>> {
        match std::fs::read_to_string(format!("/proc/{pid}/cgroup")) {
            Ok(text) => Ok(super::holder(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(Unknown::NotAllowed),
            Err(_) => Err(Unknown::Failed),
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod native {
    use super::Holder;
    use crate::{Known, Unknown};

    pub(super) fn read(_pid: u32) -> Known<Option<Holder>> {
        Err(Unknown::NotSupported)
    }
}

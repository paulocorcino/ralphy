//! What a process belongs to, for the "Belongs to" column (ADR-0107 D4): a
//! console wins over an engine container, and a container over an operating
//! system service. The daemon decides it, because `ralphy-machine` knows no
//! console (ADR-0107 D2).

use ralphy_machine::cgroup::{Container, Holder};

use crate::session::SessionId;

/// What holds one process.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the top consumers view of the machine reads it")
)]
pub(crate) enum BelongsTo {
    Console(SessionId),
    Container(Container),
    /// The service names: a Windows PID may host several.
    Service(Vec<String>),
    Unknown,
}

/// What `process` belongs to: the console the process registry names, else
/// the engine container of its cgroup, else its systemd unit or its services.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the top consumers view of the machine reads it")
)]
pub(crate) fn belongs_to(
    console: Option<SessionId>,
    cgroup: Option<&Holder>,
    services: &[String],
) -> BelongsTo {
    if let Some(id) = console {
        return BelongsTo::Console(id);
    }
    match cgroup {
        Some(Holder::Container(container)) => BelongsTo::Container(container.clone()),
        Some(Holder::Unit(unit)) => BelongsTo::Service(vec![unit.clone()]),
        None if services.is_empty() => BelongsTo::Unknown,
        None => BelongsTo::Service(services.to_vec()),
    }
}

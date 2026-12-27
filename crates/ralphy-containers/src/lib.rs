//! The container engines of this machine (ADR-0105). One API client reads every
//! engine, over a local socket or an **engine tunnel**, and an answer holds only
//! the fields that may be shown (D17). No other crate names `bollard` or an
//! engine program.

mod answer;
mod client;
mod detail;
mod endpoint;
mod error;
mod kind;
mod limits;
mod list;
mod live;
mod logs;
mod operation;
mod place;
mod search;
mod settings;
mod shown;
mod state;
mod transport;
mod tunnel;
mod wsl;

pub use answer::{EngineAnswer, FoundEngine};
pub use client::Engine;
pub use endpoint::{Endpoint, EndpointRefused};
pub use error::EngineError;
pub use kind::EngineKind;
pub use limits::{Limits, WatchTimes};
pub use logs::{LogLine, LogStream};
pub use operation::ContainerOperation;
pub use place::Place;
pub use search::{EngineSearch, Found, LateEngine, SearchFailed, TriedAddress};
pub use shown::{
    Command, ComposeProject, ContainerDetail, ContainerHealth, ContainerList, ContainerLoad,
    ContainerState, EngineContainer, EngineFacts, HealthResult, HealthStatus, Label, LoadSample,
    Masked, Mount, Port, Protocol, ResourceLimits, Restart, RestartPolicy, Variable,
};
pub use state::{EngineReason, EngineState};
pub use transport::Transport;
pub use tunnel::{TunnelCommand, TunnelEnd};
pub use wsl::{SweepFailed, TunnelMarker, WslContainers};

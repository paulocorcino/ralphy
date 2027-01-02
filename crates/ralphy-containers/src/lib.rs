//! The container engines of this machine (ADR-0105). One API client reads every
//! engine, over a local socket or an **engine tunnel**, and an answer holds only
//! the fields that may be shown (D17). No other crate names `bollard` or an
//! engine program.

mod aliases;
mod answer;
mod client;
mod counts;
mod detail;
mod endpoint;
mod error;
mod exec;
mod kind;
mod limits;
mod list;
mod live;
mod logs;
mod objects;
mod operation;
mod origin;
mod place;
mod program;
mod pull;
mod raw;
mod reference;
mod removal;
mod said;
mod search;
mod settings;
mod shell;
mod shown;
mod state;
mod transport;
mod tunnel;
mod wsl;

pub use answer::{EngineAnswer, FoundEngine};
pub use client::Engine;
pub use counts::ListCounts;
pub use endpoint::{Endpoint, EndpointRefused};
pub use error::{EngineCause, EngineError};
pub use kind::EngineKind;
pub use limits::{Limits, WatchTimes};
pub use logs::{LogLine, LogStream};
pub use operation::{ContainerOperation, IsEnding};
pub use place::Place;
pub use program::Programs;
pub use pull::PullRefused;
pub use reference::ImageReference;
pub use removal::{
    ConfirmedItem, Halt, HaltNow, ItemKind, KeptItem, KeptWhy, NamedItem, RemovalItem, RemovalPlan,
    RemovalProgress, RemovalReport, RemovalTarget, ReportedItem, UnknownItem,
};
pub use said::EngineText;
pub use search::{EngineSearch, Found, LateEngine, SearchFailed, TriedAddress};
pub use shell::{ShellOffer, ShellRefused, ShellStays, ShellToken};
pub use shown::{
    Change, ChangeKind, ContainerNetwork, ContainerOrigin, LabelPaths, Layer, Neighbor,
    RebuiltDockerfile, RebuiltLine, RunShell,
};
pub use shown::{
    Command, ComposeProject, ContainerDetail, ContainerHealth, ContainerList, ContainerLoad,
    ContainerState, EngineContainer, EngineFacts, HealthResult, HealthStatus, Label, LoadSample,
    Masked, Mount, Port, Protocol, ResourceLimits, Restart, RestartPolicy, Variable,
};
pub use shown::{ContainerValues, RevealedLabel, RevealedMount, RevealedVariable, SecretText};
pub use shown::{
    EngineImage, EngineNetwork, EngineVolume, ImageDetail, NamedImage, NetworkDetail,
    NetworkMember, ObjectDetail, ObjectKind, Objects, UsingContainer, VolumeDetail, VolumeMount,
    VolumeSize,
};
pub use state::{EngineReason, EngineState};
pub use transport::Transport;
pub use tunnel::{TunnelCommand, TunnelEnd};
pub use wsl::{SweepFailed, TunnelMarker, WslContainers};

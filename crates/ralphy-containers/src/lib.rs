//! The container engines of this machine (ADR-0105). One API client reads every
//! engine, over a local socket or an **engine tunnel**, and an answer holds only
//! the fields that may be shown (D17). No other crate names `bollard` or an
//! engine program.

mod client;
mod endpoint;
mod error;
mod kind;
mod limits;
mod list;
mod shown;
mod transport;
mod tunnel;

pub use client::Engine;
pub use endpoint::{Endpoint, EndpointRefused};
pub use error::EngineError;
pub use kind::EngineKind;
pub use limits::Limits;
pub use shown::{
    Command, ComposeProject, ContainerList, ContainerState, EngineContainer, EngineFacts, Masked,
    Port, Protocol,
};
pub use transport::Transport;
pub use tunnel::TunnelCommand;

//! The limits of every read (ADR-0105 D21). A test passes short ones.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// One API call, from the request to the end of its answer.
    pub call: Duration,
    /// The negotiation and the `ping` of a new client on an engine tunnel.
    pub tunnel_health: Duration,
    /// The same on a socket or a pipe.
    pub socket_health: Duration,
    /// The whole search for the engines of this machine.
    pub search: Duration,
    /// The containers of one list answer; the rest is counted.
    pub containers: usize,
    /// How long an unused engine tunnel stays open. The pool looks once per
    /// this time, so a tunnel closes between one and two of them. It is longer
    /// than the 5 s between two load samples (measured, spike T7).
    pub idle: Duration,
    /// The unused engine tunnels that stay open.
    pub idle_tunnels: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            call: Duration::from_secs(10),
            tunnel_health: Duration::from_secs(5),
            socket_health: Duration::from_secs(2),
            search: Duration::from_secs(3),
            containers: 2_000,
            idle: Duration::from_secs(15),
            idle_tunnels: 2,
        }
    }
}

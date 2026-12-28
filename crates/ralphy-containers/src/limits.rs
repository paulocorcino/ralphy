//! The limits of every read (ADR-0105 D21). A test passes short ones.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// One API call, from the request to the end of its answer.
    pub call: Duration,
    /// The start of a container, or a command in one.
    pub operation: Duration,
    /// What a stop or a restart may take after the stop time of the container.
    pub after_stop: Duration,
    /// Any operation on a container. A page waits 60 s for its reply.
    pub longest_operation: Duration,
    /// What of that time a restart keeps for its start, when it is a stop and then a start.
    pub start_after_stop: Duration,
    /// The negotiation and the `ping` of a new client on an engine tunnel.
    pub tunnel_health: Duration,
    /// The same on a socket or a pipe.
    pub socket_health: Duration,
    /// The whole search for the engines of this machine.
    pub search: Duration,
    /// The containers of one list answer; the rest is counted.
    pub containers: usize,
    /// The running containers of one load sample.
    pub sampled: usize,
    /// The bytes of one detail answer.
    pub detail: usize,
    /// The images, the volumes or the networks of one list answer; the rest is counted.
    pub objects: usize,
    /// The newest images whose histories say which is built on which.
    pub compared: usize,
    /// The measure of the volume sizes, which the engine takes seconds for.
    pub volume_sizes: Duration,
    /// How long the counts of the images, volumes and networks can take after the list of
    /// the containers that they are read with.
    pub counts_after: Duration,
    /// A part of an origin answer that the answer can go without, as the files that a
    /// container changed.
    pub extra: Duration,
    /// The bytes that are read of the answer about the files that a container changed.
    pub changes: usize,
    /// The lines that a log follow starts with.
    pub log_tail: usize,
    /// How long an unused engine tunnel stays open. The pool looks once per
    /// this time, so a tunnel closes between one and two of them. It is longer
    /// than the 5 s between two load samples (measured, spike T7).
    pub idle: Duration,
    /// The unused engine tunnels that stay open.
    pub idle_tunnels: usize,
    /// How long the program of a tunnel may run after its pipes are closed.
    pub tunnel_exit: Duration,
    pub watch: WatchTimes,
}

/// How often a daemon looks at an engine while a page shows it (ADR-0105 D7,
/// D13, D14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchTimes {
    /// The changes within this time are told once.
    pub group: Duration,
    pub load: Duration,
    /// A limited engine may send no event, so its list is read this often.
    pub limited: Duration,
    /// A quiet stream is told from a dead one by a `ping`.
    pub ping: Duration,
    /// The shortest time between two openings of one event stream.
    pub reopen: Duration,
}

impl Default for WatchTimes {
    fn default() -> Self {
        Self {
            group: Duration::from_millis(250),
            load: Duration::from_secs(5),
            limited: Duration::from_secs(30),
            ping: Duration::from_secs(60),
            reopen: Duration::from_secs(5),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            call: Duration::from_secs(10),
            operation: Duration::from_secs(20),
            after_stop: Duration::from_secs(10),
            longest_operation: Duration::from_secs(50),
            start_after_stop: Duration::from_secs(10),
            tunnel_health: Duration::from_secs(5),
            socket_health: Duration::from_secs(2),
            search: Duration::from_secs(3),
            containers: 2_000,
            sampled: 50,
            detail: 1024 * 1024,
            objects: 2_000,
            compared: 200,
            volume_sizes: Duration::from_secs(30),
            counts_after: Duration::from_millis(250),
            extra: Duration::from_secs(5),
            changes: 16 * 1024 * 1024,
            log_tail: 500,
            idle: Duration::from_secs(15),
            idle_tunnels: 2,
            tunnel_exit: Duration::from_secs(30),
            watch: WatchTimes::default(),
        }
    }
}

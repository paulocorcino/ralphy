//! The open ports of the machine (ADR-0107 D5, D16): the listening TCP sockets
//! and the UDP sockets that take any sender, where each listens, its PID when
//! the system gives it, and its service or cgroup unit. The
//! parsers of the system's tables are pure functions, compiled everywhere;
//! only the native reads are behind `#[cfg]`.

use std::net::IpAddr;

use crate::cgroup::Holder;

pub mod join;
pub mod linux;
pub mod linux_udp;
pub mod macos;
pub mod system;
pub mod windows;

/// The protocol of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Protocol {
    Tcp,
    Udp,
}

/// Who can reach a listening socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// It listens on a loopback address: only this machine reaches it.
    ThisMachine,
    /// It listens on every address, or on an address of a network interface.
    Network,
}

impl Reach {
    /// The reach of a socket that listens on `address`, an IPv4 address mapped
    /// into IPv6 too.
    pub fn of(address: IpAddr) -> Self {
        if address.to_canonical().is_loopback() {
            Self::ThisMachine
        } else {
            Self::Network
        }
    }
}

/// Why a fact of a listening socket, or the rest of the list, is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The table or the dump ends before the rows its header counts.
    ShortTable,
    /// A record is longer than the rest of the buffer, or shorter than its layout.
    ShortRecord,
    /// The kernel gives no cgroup of a socket (Linux before 5.8).
    NoCgroupId,
    /// The cgroup of the socket is not one this system shows.
    GroupNotFound,
    /// No process of this user holds the socket, and the system shows the
    /// open files of another user's processes only to that user.
    OtherUser,
    /// A socket of this user that no process of this user holds now.
    NoProcess,
    /// The system refuses it to a normal user.
    NotAllowed,
    /// This system does not have this fact.
    NotOnThisSystem,
    /// UDP has no connections to count.
    NoConnections,
    /// The sockets of this system are not read yet.
    NotReadYet,
    /// The call failed, or its answer could not be read.
    Failed,
}

impl Why {
    /// The reason a person reads.
    pub fn text(self) -> &'static str {
        match self {
            Self::ShortTable => "short table",
            Self::ShortRecord => "short record",
            Self::NoCgroupId => "this kernel does not name the owner",
            Self::GroupNotFound => "the owner's group is not visible here",
            Self::OtherUser => "it belongs to another user",
            Self::NoProcess => "no process holds it now",
            Self::NotAllowed => "the system does not allow it",
            Self::NotOnThisSystem => "this system does not have it",
            Self::NoConnections => "UDP has no connections",
            Self::NotReadYet => "not read on this system yet",
            Self::Failed => "the system did not answer",
        }
    }
}

/// A fact of a listening socket, or why it is unknown.
pub type Fact<T> = Result<T, Why>;

/// One listening TCP socket, or one UDP socket with no peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub port: u16,
    pub protocol: Protocol,
    /// The address it listens on: `0.0.0.0` or `::` for every address.
    pub address: IpAddr,
    pub reach: Reach,
    pub pid: Fact<u32>,
    /// The user that opened it (Linux and macOS).
    pub uid: Fact<u32>,
    /// The service or program the system names as its owner (Windows).
    pub service: Fact<String>,
    /// What its cgroup names (Linux): `None` when it names no unit and no container.
    pub unit: Fact<Option<Holder>>,
    /// The open connections it took.
    pub connections: Fact<u32>,
}

/// The listening sockets of one read, and why the read stopped before the end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listeners {
    pub rows: Vec<Listener>,
    /// `None` when every socket was read.
    pub cut: Option<Why>,
}

/// The listening sockets of this machine now.
pub fn read() -> Listeners {
    native_read()
}

#[cfg(target_os = "linux")]
use linux::read as native_read;
#[cfg(not(any(windows, target_os = "linux")))]
use macos::read as native_read;
#[cfg(windows)]
use windows::read as native_read;

#[cfg(test)]
mod tests;

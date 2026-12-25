//! One `NETLINK_SOCK_DIAG` dump of the listening and the connected TCP
//! sockets, v4 and v6, with the uid, the inode and the cgroup id of each
//! (`sock_diag(7)`); the UDP sockets are in `linux_udp.rs`. The structs
//! are not in `libc`: the offsets below are `struct nlmsghdr`
//! (`include/uapi/linux/netlink.h`) and `struct inet_diag_msg`
//! (`include/uapi/linux/inet_diag.h`). The parser is a pure function, compiled
//! everywhere; it checks each length before it reads.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::join::End;
use super::{Fact, Listener, Protocol, Reach, Why};
use crate::cgroup;
use crate::parse::{u16_at, u32_at};

pub const AF_INET: u8 = 2;
pub const AF_INET6: u8 = 10;
/// `TCP_LISTEN` and `TCP_ESTABLISHED` of `include/net/tcp_states.h`.
const TCP_LISTEN: u8 = 10;
const TCP_ESTABLISHED: u8 = 1;
const NLMSG_HEADER: usize = 16;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const SOCK_DIAG_BY_FAMILY: u16 = 20;
/// Offsets in `struct inet_diag_msg`, and its size.
const FAMILY: usize = 0;
const STATE: usize = 1;
const PORT: usize = 4;
const ADDRESS: usize = 8;
const UID: usize = 64;
const INODE: usize = 68;
const MESSAGE: usize = 72;
/// `INET_DIAG_CGROUP_ID`, sent from Linux 5.8.
const CGROUP_ID: u16 = 21;
/// `struct nlattr`, and the type bits of its `nla_type`.
const ATTRIBUTE_HEADER: usize = 4;
const ATTRIBUTE_TYPE: u16 = 0x3fff;

/// One listening TCP socket, or one UDP socket with no peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Socket {
    pub protocol: Protocol,
    pub address: IpAddr,
    pub port: u16,
    pub uid: u32,
    pub inode: u64,
    /// `None` when the kernel does not send it.
    pub cgroup: Option<u64>,
}

/// The sockets of one buffer of a dump, and whether the dump ended in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// The sockets that listen.
    pub sockets: Vec<Socket>,
    /// This machine's end of each open connection.
    pub ends: Vec<End>,
    /// The buffer held the message that ends the dump.
    pub done: bool,
    /// Why the parse stopped before the end of the buffer.
    pub cut: Option<Why>,
}

impl Batch {
    fn take(&mut self, kind: u16, body: &[u8]) {
        match kind {
            NLMSG_DONE => self.done = true,
            NLMSG_ERROR => self.cut = Some(Why::Failed),
            SOCK_DIAG_BY_FAMILY => match (state(body), socket(body)) {
                (Some(TCP_LISTEN), Ok(socket)) => self.sockets.extend(socket),
                (Some(TCP_ESTABLISHED), Ok(socket)) => {
                    self.ends.extend(socket.map(|s| (s.address, s.port)));
                }
                (Some(_), Ok(_)) => {}
                (None, _) => self.cut = Some(Why::ShortTable),
                (_, Err(why)) => self.cut = Some(why),
            },
            _ => {}
        }
    }
}

/// The listening sockets of one buffer of a dump. A message whose length
/// passes the end of the buffer stops the parse with the sockets before it.
pub fn dump(buffer: &[u8]) -> Batch {
    let mut batch = Batch::default();
    let mut rest = buffer;
    while !rest.is_empty() && !batch.done && batch.cut.is_none() {
        rest = if let Some((kind, body, next)) = message(rest) {
            batch.take(kind, body);
            next
        } else {
            batch.cut = Some(Why::ShortTable);
            &[]
        };
    }
    batch
}

/// The type and the body of the first message of `rest`, and the messages after it.
fn message(rest: &[u8]) -> Option<(u16, &[u8], &[u8])> {
    let length = usize::try_from(u32_at(rest, 0)?).ok()?;
    let kind = u16_at(rest, 4)?;
    let body = rest.get(NLMSG_HEADER..length)?;
    Some((kind, body, rest.get(aligned(length)..).unwrap_or_default()))
}

/// The state of one `inet_diag_msg`.
fn state(body: &[u8]) -> Option<u8> {
    body.get(STATE).copied()
}

/// The socket of one `inet_diag_msg`; `None` for another address family.
fn socket(body: &[u8]) -> Fact<Option<Socket>> {
    let fixed = body.get(..MESSAGE).ok_or(Why::ShortTable)?;
    let at = fixed.get(ADDRESS..).ok_or(Why::ShortTable)?;
    let address = match fixed.get(FAMILY) {
        Some(&AF_INET) => at
            .first_chunk::<4>()
            .map(|a| IpAddr::V4(Ipv4Addr::from(*a))),
        Some(&AF_INET6) => at
            .first_chunk::<16>()
            .map(|a| IpAddr::V6(Ipv6Addr::from(*a))),
        _ => return Ok(None),
    };
    let fields = (
        address,
        fixed.get(PORT..).and_then(<[u8]>::first_chunk),
        u32_at(fixed, UID),
        u32_at(fixed, INODE),
    );
    let (Some(address), Some(port), Some(uid), Some(inode)) = fields else {
        return Err(Why::ShortTable);
    };
    Ok(Some(Socket {
        protocol: Protocol::Tcp,
        address,
        port: u16::from_be_bytes(*port),
        uid,
        inode: u64::from(inode),
        cgroup: cgroup_id(body.get(MESSAGE..).unwrap_or_default()),
    }))
}

/// The `INET_DIAG_CGROUP_ID` among the attributes after an `inet_diag_msg`.
fn cgroup_id(mut rest: &[u8]) -> Option<u64> {
    while let (Some(length), Some(kind)) = (u16_at(rest, 0), u16_at(rest, 2)) {
        let length = usize::from(length);
        let payload = rest.get(ATTRIBUTE_HEADER..length)?;
        if kind & ATTRIBUTE_TYPE == CGROUP_ID {
            return Some(u64::from_ne_bytes(*payload.first_chunk()?));
        }
        rest = rest.get(aligned(length)..).unwrap_or_default();
    }
    None
}

/// What names the owner of a socket of this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owners {
    /// The user the daemon runs as.
    pub uid: u32,
    /// The PID of each socket inode a process of that user holds.
    pub pids: Fact<HashMap<u64, u32>>,
    /// The path of each cgroup, by its id.
    pub groups: HashMap<u64, String>,
}

/// The listeners of `sockets`, with the PID and the unit `owners` gives each.
pub fn listeners(sockets: &[Socket], owners: &Owners) -> Vec<Listener> {
    sockets
        .iter()
        .map(|socket| Listener {
            port: socket.port,
            protocol: socket.protocol,
            address: socket.address,
            reach: Reach::of(socket.address),
            pid: pid_of(socket, owners),
            uid: Ok(socket.uid),
            service: Err(Why::NotOnThisSystem),
            unit: socket
                .cgroup
                .ok_or(Why::NoCgroupId)
                .and_then(|id| owners.groups.get(&id).ok_or(Why::GroupNotFound))
                .map(|path| cgroup::holder(&format!("0::{path}"))),
            connections: Err(Why::NoConnections),
        })
        .collect()
}

fn pid_of(socket: &Socket, owners: &Owners) -> Fact<u32> {
    let pids = owners.pids.as_ref().map_err(|why| *why)?;
    let missing = if socket.uid == owners.uid {
        Why::NoProcess
    } else {
        Why::OtherUser
    };
    pids.get(&socket.inode).copied().ok_or(missing)
}

/// Netlink pads each message and each attribute to 4 bytes.
fn aligned(length: usize) -> usize {
    length.saturating_add(3) & !3
}

/// The listening sockets of this machine now.
#[cfg(target_os = "linux")]
pub(super) fn read() -> super::Listeners {
    native::read()
}

/// The user the daemon runs as.
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "FFI: geteuid")]
pub(super) fn own_uid() -> u32 {
    // SAFETY: geteuid takes nothing and cannot fail.
    unsafe { libc::geteuid() }
}

#[cfg(target_os = "linux")]
mod native {
    use std::collections::HashMap;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::fs::{DirEntryExt, MetadataExt};
    use std::path::{Path, PathBuf};

    use ralphy_proc_util::process;

    use super::{dump, listeners, own_uid, Batch, Owners, AF_INET, AF_INET6, SOCK_DIAG_BY_FAMILY};
    use crate::ports::join::count_connections;
    use crate::ports::{linux_udp, Fact, Listeners, Why};

    /// `NETLINK_SOCK_DIAG` of `include/uapi/linux/netlink.h`.
    const NETLINK_SOCK_DIAG: libc::c_int = 4;
    const NLM_F_REQUEST: u16 = 0x1;
    /// `NLM_F_ROOT | NLM_F_MATCH`: every socket the request matches.
    const NLM_F_DUMP: u16 = 0x300;
    const IPPROTO_TCP: u8 = 6;
    /// `1 << TCP_LISTEN` and `1 << TCP_ESTABLISHED`.
    const STATES: u32 = 1 << 10 | 1 << 1;
    /// The room for one read of the dump; the kernel sends at most 32 KiB at once.
    const BUFFER: usize = 64 * 1024;
    /// Reads of one dump before it counts as failed.
    const MAX_READS: usize = 1_024;

    /// `struct nlmsghdr`.
    #[repr(C)]
    struct Header {
        length: u32,
        kind: u16,
        flags: u16,
        sequence: u32,
        port: u32,
    }

    /// `struct inet_diag_req_v2`, with a zero `struct inet_diag_sockid`: every socket.
    #[repr(C)]
    struct Request {
        header: Header,
        family: u8,
        protocol: u8,
        extensions: u8,
        pad: u8,
        states: u32,
        id: [u32; 12],
    }

    const _: () = assert!(size_of::<Request>() == 72);

    pub(super) fn read() -> Listeners {
        let mut sockets = Vec::new();
        let mut ends = Vec::new();
        let mut cut = None;
        for family in [AF_INET, AF_INET6] {
            match dump_family(family) {
                Ok(batch) => {
                    sockets.extend(batch.sockets);
                    ends.extend(batch.ends);
                    cut = cut.or(batch.cut);
                }
                Err(why) => cut = Some(why),
            }
        }
        for table in ["/proc/net/udp", "/proc/net/udp6"] {
            match std::fs::read_to_string(table) {
                Ok(text) => sockets.extend(linux_udp::sockets(&text)),
                // A kernel with no IPv6 has no `udp6`.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => cut = Some(Why::Failed),
            }
        }
        let groups = if sockets.iter().any(|socket| socket.cgroup.is_some()) {
            cgroup_dirs()
        } else {
            HashMap::new()
        };
        let owners = Owners {
            uid: own_uid(),
            pids: socket_pids(),
            groups,
        };
        let mut rows = listeners(&sockets, &owners);
        count_connections(&mut rows, &ends);
        Listeners { rows, cut }
    }

    #[expect(unsafe_code, reason = "FFI: a netlink socket")]
    fn dump_family(family: u8) -> Fact<Batch> {
        // SAFETY: socket takes three integers and touches no memory.
        let fd = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
                NETLINK_SOCK_DIAG,
            )
        };
        if fd < 0 {
            return Err(Why::Failed);
        }
        // SAFETY: `fd` is a new socket that nothing else owns.
        let socket = unsafe { OwnedFd::from_raw_fd(fd) };
        let timeout = libc::timeval {
            tv_sec: 1,
            tv_usec: 0,
        };
        let size = libc::socklen_t::try_from(size_of::<libc::timeval>()).or(Err(Why::Failed))?;
        // SAFETY: `timeout` is a valid timeval of `size` bytes that outlives the call.
        let status = unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&raw const timeout).cast(),
                size,
            )
        };
        if status != 0 {
            return Err(Why::Failed);
        }
        send(&socket, family)?;
        receive(&socket)
    }

    #[expect(unsafe_code, reason = "FFI: send")]
    fn send(socket: &OwnedFd, family: u8) -> Fact<()> {
        let request = Request {
            header: Header {
                length: 72,
                kind: SOCK_DIAG_BY_FAMILY,
                flags: NLM_F_REQUEST | NLM_F_DUMP,
                sequence: u32::from(family),
                port: 0,
            },
            family,
            protocol: IPPROTO_TCP,
            extensions: 0,
            pad: 0,
            states: STATES,
            id: [0; 12],
        };
        // SAFETY: `request` is a valid struct of `size_of::<Request>()` bytes that
        // outlives the call; with no address, netlink sends to the kernel.
        let sent = unsafe {
            libc::send(
                socket.as_raw_fd(),
                (&raw const request).cast(),
                size_of::<Request>(),
                0,
            )
        };
        if usize::try_from(sent).ok() == Some(size_of::<Request>()) {
            Ok(())
        } else {
            Err(Why::Failed)
        }
    }

    #[expect(unsafe_code, reason = "FFI: recv")]
    fn receive(socket: &OwnedFd) -> Fact<Batch> {
        let mut all = Batch::default();
        let mut buffer = vec![0u8; BUFFER];
        for _ in 0..MAX_READS {
            // SAFETY: `buffer` holds `buffer.len()` writable bytes.
            let read = unsafe {
                libc::recv(
                    socket.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    0,
                )
            };
            let read = usize::try_from(read).or(Err(Why::Failed))?;
            let batch = dump(buffer.get(..read).unwrap_or_default());
            all.sockets.extend(batch.sockets);
            all.ends.extend(batch.ends);
            if batch.done || batch.cut.is_some() {
                all.done = batch.done;
                all.cut = batch.cut;
                return Ok(all);
            }
        }
        all.cut = Some(Why::Failed);
        Ok(all)
    }

    /// The PID of each socket a process of this user holds.
    fn socket_pids() -> Fact<HashMap<u64, u32>> {
        let table = process::table().or(Err(Why::Failed))?;
        let mut pids = HashMap::new();
        for entry in table {
            // Another user's process refuses its open files, and a process
            // that ended has none: neither holds a socket to name here.
            let Ok(inodes) = process::socket_inodes(entry.pid) else {
                continue;
            };
            pids.extend(inodes.into_iter().map(|inode| (inode, entry.pid)));
        }
        Ok(pids)
    }

    /// The cgroup v2 hierarchy: at its mount point, or under `unified` on a v1 hybrid.
    fn cgroup_root() -> &'static Path {
        let v2 = Path::new("/sys/fs/cgroup");
        if v2.join("cgroup.controllers").is_file() {
            v2
        } else {
            Path::new("/sys/fs/cgroup/unified")
        }
    }

    /// The path of each directory of the cgroup v2 hierarchy, by its inode,
    /// which is the id of that cgroup.
    fn cgroup_dirs() -> HashMap<u64, String> {
        let root = cgroup_root();
        let mut groups = HashMap::new();
        if let Ok(metadata) = std::fs::metadata(root) {
            groups.insert(metadata.ino(), "/".to_owned());
        }
        let mut stack = vec![(root.to_path_buf(), String::new())];
        while let Some((dir, path)) = stack.pop() {
            stack.extend(children(&dir, &path, &mut groups));
        }
        groups
    }

    /// The child groups of `dir`, at `path` of the hierarchy, each added to `groups`.
    fn children(
        dir: &Path,
        path: &str,
        groups: &mut HashMap<u64, String>,
    ) -> Vec<(PathBuf, String)> {
        // A group removed during the walk has no children to list.
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let child = format!("{path}/{}", entry.file_name().to_string_lossy());
            groups.insert(entry.ino(), child.clone());
            found.push((entry.path(), child));
        }
        found
    }
}

//! The interop sockets of WSL: each one is a way to start a Windows program. A program uses the
//! socket that `WSL_INTEROP` names, or the one of init when it has none, as a systemd service
//! has none. One of them can stop to answer while the others work (ADR-0109, amendment of
//! 2026-12-31).

use std::path::{Path, PathBuf};

/// The variable that names the socket of a program.
pub(super) const VARIABLE: &str = "WSL_INTEROP";
/// Where WSL keeps the sockets.
pub(super) const FOLDER: &str = "/run/WSL";
#[cfg(any(unix, test))]
const SUFFIX: &str = "_interop";
/// The most sockets that one question tries after its own.
#[cfg(unix)]
const MOST: usize = 3;

/// The sockets of `folder` that this process does not use now, the oldest process first. The
/// store key passes through one, so each is a socket that root made, in a folder that only root
/// writes, of a process that runs.
#[cfg(unix)]
pub(super) fn others(folder: &Path) -> Vec<PathBuf> {
    let own = std::env::var_os(VARIABLE).map(PathBuf::from);
    let own = own.unwrap_or_else(|| folder.join(format!("1{SUFFIX}")));
    others_of(folder, &own, 0)
}

/// Only a store in WSL asks the Windows account.
#[cfg(not(unix))]
pub(super) fn others(_folder: &Path) -> Vec<PathBuf> {
    Vec::new()
}

/// [`others`] for a process that uses `own`, where `owner` stands for root.
#[cfg(unix)]
fn others_of(folder: &Path, own: &Path, owner: u32) -> Vec<PathBuf> {
    if !is_closed_folder(folder, owner) {
        return Vec::new();
    }
    let listing = match std::fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(e) => {
            tracing::debug!(error = %e, "the interop sockets cannot be listed");
            return Vec::new();
        }
    };
    // The one of init is a link to another socket.
    let own = std::fs::canonicalize(own).unwrap_or_else(|_| own.to_owned());
    let own_name = own.file_name();
    let mut sockets: Vec<(u32, PathBuf)> = listing
        .filter_map(Result::ok)
        .filter(|item| Some(item.file_name().as_os_str()) != own_name)
        .filter_map(|item| Some((pid_in(item.file_name().to_str()?)?, item.path())))
        .filter(|(pid, path)| is_socket_of(path, owner) && ralphy_proc_util::pid_is_alive(*pid))
        .collect();
    sockets.sort();
    sockets
        .into_iter()
        .map(|(_, path)| path)
        .take(MOST)
        .collect()
}

/// The process id in the name of a socket.
#[cfg(any(unix, test))]
fn pid_in(name: &str) -> Option<u32> {
    name.strip_suffix(SUFFIX)?.parse().ok()
}

/// Whether `folder` is a folder of `owner` that no other account writes. A link is not one.
#[cfg(unix)]
fn is_closed_folder(folder: &Path, owner: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(folder)
        .is_ok_and(|m| m.is_dir() && m.uid() == owner && m.mode() & 0o022 == 0)
}

#[cfg(unix)]
fn is_socket_of(path: &Path, owner: u32) -> bool {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket() && m.uid() == owner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_socket_name_of_wsl_has_a_process() {
        assert_eq!(pid_in("609_interop"), Some(609));
        for name in [
            "_interop",
            "609",
            "x_interop",
            "-1_interop",
            "609_interop.old",
        ] {
            assert_eq!(pid_in(name), None, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_a_live_socket_of_the_owner_is_another_way() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        use std::os::unix::net::UnixListener;

        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("WSL");
        std::fs::create_dir(&folder).unwrap();
        let mode = |bits| std::fs::set_permissions(&folder, PermissionsExt::from_mode(bits));
        mode(0o755).unwrap();
        let me = std::fs::metadata(&folder).unwrap().uid();
        let named = |pid: u32| folder.join(format!("{pid}{SUFFIX}"));
        let mut children: Vec<_> = (0..6)
            .map(|_| {
                let mut child = std::process::Command::new("sleep");
                child.arg("60").spawn().unwrap()
            })
            .collect();
        let mut pids: Vec<u32> = children.iter().map(std::process::Child::id).collect();
        pids.sort_unstable();
        let own = named(pids[0]);
        let _listeners: Vec<_> = pids[..5]
            .iter()
            .map(|pid| UnixListener::bind(named(*pid)).unwrap())
            .collect();
        // Not sockets: a plain file of a live process, and a link to a socket.
        std::fs::write(named(pids[5]), "").unwrap();
        std::os::unix::fs::symlink(&own, named(1)).unwrap();
        // No process has this id: it is over the limit of Linux and macOS.
        let _dead = UnixListener::bind(named(99_999_999)).unwrap();

        let three: Vec<PathBuf> = pids[1..4].iter().map(|pid| named(*pid)).collect();
        assert_eq!(others_of(&folder, &own, me), three);
        // As with init: the socket in use is known by a link to it.
        assert_eq!(others_of(&folder, &named(1), me), three);
        let none: Vec<PathBuf> = Vec::new();
        assert_eq!(others_of(&folder, &own, me + 1), none);
        mode(0o777).unwrap();
        assert_eq!(others_of(&folder, &own, me), none);
        for child in &mut children {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
}

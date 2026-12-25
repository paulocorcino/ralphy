//! Whether a port is part of the operating system (ADR-0107 D16), so that a
//! view can leave it out: by the folder of its program on Windows and macOS,
//! by its user on Linux. The rules are pure functions, compiled everywhere.

use super::{Fact, Listener};
use crate::cgroup::Holder;

/// The process of the Windows kernel, which has no program file.
const WINDOWS_KERNEL: u32 = 4;
/// Folders of Windows whose programs hold the ports of something else: the
/// relay of WSL, and the scripts of PowerShell.
const WINDOWS_HOSTS: [&str; 3] = [
    r"system32\lxss\",
    r"system32\windowspowershell\",
    r"syswow64\windowspowershell\",
];
/// The folders of the programs of macOS.
const MACOS_FOLDERS: [&str; 4] = ["/System/", "/usr/libexec/", "/usr/sbin/", "/sbin/"];
/// The first uid of a person (`UID_MIN` of login.defs(5)).
const FIRST_PERSON: u32 = 1_000;
/// The uids systemd gives to a service while it runs, and `nobody` (systemd.exec(5)).
const PASSING_UIDS: std::ops::RangeInclusive<u32> = 61_184..=65_534;
/// The engines whose service holds the ports its containers publish.
const ENGINES: [&str; 3] = ["docker", "containerd", "podman"];

/// Windows: the kernel, or a program under `folder`, the folder of Windows. A
/// program whose path is not known is not part of the system.
pub fn windows(pid: Option<u32>, path: Option<&str>, folder: &str) -> bool {
    if pid == Some(WINDOWS_KERNEL) {
        return true;
    }
    let folder = format!(r"{}\", folder.trim_end_matches('\\').to_lowercase());
    path.map(str::to_lowercase)
        .as_deref()
        .and_then(|path| path.strip_prefix(&folder))
        .is_some_and(|rest| !WINDOWS_HOSTS.iter().any(|host| rest.starts_with(host)))
}

/// macOS: a program in one of its own folders.
pub fn macos(path: Option<&str>) -> bool {
    path.is_some_and(|path| MACOS_FOLDERS.iter().any(|folder| path.starts_with(folder)))
}

/// Linux: a socket of a user that is no person and not `own`, the user of the
/// daemon, unless a container engine holds it, or can: an engine runs as root.
pub fn linux(uid: Option<u32>, own: u32, unit: Fact<Option<&Holder>>) -> bool {
    let engine = match unit {
        Ok(Some(Holder::Container(_))) => true,
        Ok(Some(Holder::Unit(name))) => ENGINES.iter().any(|engine| name.contains(engine)),
        Ok(None) => false,
        Err(_) => uid == Some(0),
    };
    let no_person = |uid: u32| uid < FIRST_PERSON || PASSING_UIDS.contains(&uid);
    !engine && uid.is_some_and(|uid| uid != own && no_person(uid))
}

/// Whether `listener`, held by the program at `path`, is part of this system.
#[cfg(windows)]
pub fn is_system(listener: &Listener, path: Option<&str>) -> bool {
    let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
    windows(listener.pid.ok(), path, &folder)
}

/// Whether `listener`, held by the program at `path`, is part of this system.
#[cfg(target_os = "macos")]
pub fn is_system(_listener: &Listener, path: Option<&str>) -> bool {
    macos(path)
}

/// Whether `listener`, held by the program at `path`, is part of this system.
#[cfg(target_os = "linux")]
pub fn is_system(listener: &Listener, _path: Option<&str>) -> bool {
    let unit = listener.unit.as_ref().map(Option::as_ref);
    let unit = unit.map_err(|why| *why);
    linux(listener.uid.ok(), super::linux::own_uid(), unit)
}

/// Not known on another system, where no socket is read.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn is_system(_listener: &Listener, _path: Option<&str>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{linux, macos, windows};
    use crate::cgroup::{Container, Engine, Holder};
    use crate::ports::Why;

    #[test]
    fn a_program_of_windows_is_system() {
        for (pid, path, system) in [
            (Some(4), None, true),
            (Some(9), Some(r"C:\WINDOWS\system32\svchost.exe"), true),
            (
                Some(9),
                Some(r"C:\Windows\System32\lxss\wslrelay.exe"),
                false,
            ),
            (
                Some(9),
                Some(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
                false,
            ),
            (
                Some(9),
                Some(r"C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe"),
                false,
            ),
            (Some(9), Some(r"C:\Windows.old\x.exe"), false),
            (Some(9), Some(r"C:\Program Files\nodejs\node.exe"), false),
            (Some(9), None, false),
        ] {
            assert_eq!(
                windows(pid, path, r"C:\Windows"),
                system,
                "{pid:?} {path:?}"
            );
        }
    }

    #[test]
    fn a_program_of_macos_is_system() {
        assert!(macos(Some("/usr/libexec/rapportd")));
        assert!(macos(Some(
            "/System/Library/CoreServices/ControlCenter.app/x"
        )));
        assert!(!macos(Some("/usr/local/bin/node")));
        assert!(!macos(Some("/Applications/Docker.app/x")));
        assert!(!macos(None));
    }

    #[test]
    fn a_linux_port_of_no_person_is_system() {
        let unit = |name: &str| Ok(Some(Holder::Unit(name.to_owned())));
        let hidden = || Err(Why::NoCgroupId);
        let container = Ok(Some(Holder::Container(Container {
            engine: Engine::Podman,
            id: "0123456789ab".to_owned(),
        })));
        for (uid, own, holder, system) in [
            (Some(0), 1000, unit("ssh.service"), true),
            (Some(61_184), 1000, hidden(), true),
            (Some(65_534), 1000, Ok(None), true),
            (Some(1001), 1000, Ok(None), false),
            (Some(1_200_000), 1000, Ok(None), false),
            (Some(0), 0, Ok(None), false),
            // The proxy of a UDP port of Docker: root, in no known unit.
            (Some(0), 1000, hidden(), false),
            (Some(0), 1000, Ok(None), true),
            (Some(0), 1000, unit("docker.service"), false),
            (Some(0), 1000, container, false),
            (None, 1000, Ok(None), false),
        ] {
            let unit = holder
                .as_ref()
                .map(Option::as_ref)
                .map_err(|why: &Why| *why);
            assert_eq!(linux(uid, own, unit), system, "{uid:?} {holder:?}");
        }
    }
}

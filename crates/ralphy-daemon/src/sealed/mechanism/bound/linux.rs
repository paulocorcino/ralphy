//! The three values of the machine binding, as a Linux system gives them with no root, and
//! whether they are the same at the next start.

use std::path::Path;

use super::Machine;

/// The machine whose `/etc/machine-id` holds `machine_id` and whose root file system has the
/// UUID `root_uuid`, both as the system writes them, with a line end.
pub(super) fn machine_of(machine_id: &str, root_uuid: &str, uid: u32) -> Result<Machine, String> {
    let (machine_id, root_uuid) = (machine_id.trim_ascii_end(), root_uuid.trim_ascii_end());
    let is_hex = |b: u8| b.is_ascii_hexdigit();
    if machine_id.len() != 32 || !machine_id.bytes().all(is_hex) {
        return Err("this system has no machine id in /etc/machine-id".to_owned());
    }
    let is_uuid = !root_uuid.is_empty() && root_uuid.bytes().all(|b| is_hex(b) || b == b'-');
    if !is_uuid {
        return Err("the root file system has no UUID".to_owned());
    }
    Ok(Machine::of(&[
        machine_id.as_bytes(),
        root_uuid.as_bytes(),
        &uid.to_le_bytes(),
    ]))
}

/// The real uid in the text of `/proc/self/status`.
pub(super) fn uid_in(status: &str) -> Option<u32> {
    let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    line.split_ascii_whitespace().next()?.parse().ok()
}

/// Whether the machine id in the file `path` stays, by the text of `/proc/self/mountinfo`. When
/// `/etc` cannot be written, systemd makes a new id at each start and mounts it over the file;
/// a container can get an id of its own in the same way.
pub(super) fn id_stays(mountinfo: &str, path: &str) -> Result<(), String> {
    let mounts = mountinfo.lines().filter_map(mount_in);
    let holds_it = mounts.filter(|(point, _)| Path::new(path).starts_with(point));
    // Of two mounts at one place, the last one covers the other.
    let (point, kind) = holds_it
        .max_by_key(|(point, _)| point.len())
        .ok_or("the list of the mounts does not say where the machine id is")?;
    if point == path {
        return Err(format!(
            "another file is mounted over {path}, so its machine id can change at the next start"
        ));
    }
    if ["tmpfs", "ramfs", "overlay"].contains(&kind) {
        return Err(format!(
            "{path} is on a file system of the kind {kind}, so its machine id can change at the \
             next start"
        ));
    }
    Ok(())
}

/// The mount point and the kind of file system of one line. A space in the point stays `\040`:
/// no such point holds the machine id.
fn mount_in(line: &str) -> Option<(&str, &str)> {
    let (mount, system) = line.split_once(" - ")?;
    Some((mount.split(' ').nth(4)?, system.split(' ').next()?))
}

/// Whether the kernel line `cmdline` starts a live system of dracut (Fedora): its root has a
/// UUID, and is new at each start. The root of the other live systems has no UUID.
pub(super) fn is_live(cmdline: &str) -> bool {
    cmdline
        .split_ascii_whitespace()
        .any(|word| word == "rd.live.image")
}

#[cfg(target_os = "linux")]
const MACHINE_ID: &str = "/etc/machine-id";

/// Whether a binding made now opens at the next start.
#[cfg(target_os = "linux")]
pub(super) fn machine_stays([mountinfo, cmdline]: [&str; 2]) -> Result<(), String> {
    let path = std::fs::canonicalize(MACHINE_ID).map_err(|e| format!("{MACHINE_ID}: {e}"))?;
    id_stays(&read(mountinfo)?, &path.to_string_lossy())?;
    if is_live(&read(cmdline)?) {
        return Err("this is a live system, which is new at each start".to_owned());
    }
    Ok(())
}

/// The machine; `findmnt` has the time `limit`.
#[cfg(target_os = "linux")]
pub(super) fn this_machine(limit: std::time::Duration) -> Result<Machine, String> {
    let machine_id = read(MACHINE_ID)?;
    let uid = uid_in(&read("/proc/self/status")?).ok_or("this process has no uid")?;
    machine_of(&machine_id, &root_uuid(limit)?, uid)
}

#[cfg(target_os = "linux")]
fn read(path: &str) -> Result<String, String> {
    std::fs::read(path)
        .map(|text| String::from_utf8_lossy(&text).into_owned())
        .map_err(|e| format!("reading {path}: {e}"))
}

/// What `findmnt` says about the root file system: one line, empty when it has no UUID.
#[cfg(target_os = "linux")]
fn root_uuid(limit: std::time::Duration) -> Result<String, String> {
    use crate::sealed::mechanism::child;
    const CAP: u64 = 4096;
    let mut findmnt = std::process::Command::new(child::system_program("findmnt")?);
    findmnt.args(["-no", "UUID", "/"]);
    let said = child::run(findmnt, None, limit, CAP)?;
    Ok(String::from_utf8_lossy(&said).into_owned())
}

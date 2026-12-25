//! The three values of the machine binding, as a Linux system gives them with no root.

/// The real uid in the text of `/proc/self/status`.
pub(super) fn uid_in(status: &str) -> Option<u32> {
    let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    line.split_ascii_whitespace().next()?.parse().ok()
}

#[cfg(target_os = "linux")]
pub(super) fn this_machine() -> Result<super::Machine, String> {
    let machine_id = read("/etc/machine-id")?;
    let uid = uid_in(&read("/proc/self/status")?).ok_or("this process has no uid")?;
    super::Machine::new(&machine_id, &root_uuid()?, uid)
}

#[cfg(target_os = "linux")]
fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("reading {path}: {e}"))
}

/// What `findmnt` says about the root file system: one line, empty when it has no UUID.
#[cfg(target_os = "linux")]
fn root_uuid() -> Result<String, String> {
    // The start of the daemon waits for it.
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(3);
    const CAP: u64 = 4096;
    let mut findmnt = std::process::Command::new("findmnt");
    findmnt.args(["-no", "UUID", "/"]);
    let said = crate::sealed::mechanism::child::output_of(findmnt, LIMIT, CAP)?;
    String::from_utf8(said).map_err(|e| format!("reading what findmnt said: {e}"))
}

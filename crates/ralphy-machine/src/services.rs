//! The operating system service of each process (ADR-0107 D4): the Windows
//! services a PID hosts, or on macOS the path of its coalition's leader. The
//! list builders are pure functions, compiled everywhere; only the native
//! reads are behind `#[cfg]`. Linux names a service by the systemd unit of
//! the process's cgroup (`cgroup`).

use std::collections::BTreeMap;

use crate::Known;

/// The service names of each process that hosts or belongs to one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Services {
    by_pid: BTreeMap<u32, Vec<String>>,
}

impl Services {
    /// The services of process `pid`; empty when it has none.
    pub fn of(&self, pid: u32) -> &[String] {
        self.by_pid.get(&pid).map_or(&[], Vec::as_slice)
    }

    /// The list of `(pid, service name)` pairs of the service manager, one
    /// entry per PID. A service with PID 0 runs in no process yet: it is left out.
    pub fn windows(entries: impl IntoIterator<Item = (u32, String)>) -> Self {
        let mut by_pid: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (pid, name) in entries.into_iter().filter(|(pid, _)| *pid != 0) {
            by_pid.entry(pid).or_default().push(name);
        }
        Self { by_pid }
    }

    /// Each member of a coalition with more than one member, named by the
    /// path of the coalition's leader, as `path_of` gives it. A process alone in
    /// its coalition belongs to no service.
    pub fn coalitions(
        members: &[CoalitionMember],
        path_of: impl Fn(u32) -> Option<String>,
    ) -> Self {
        let mut groups: BTreeMap<u64, Vec<&CoalitionMember>> = BTreeMap::new();
        for member in members {
            groups.entry(member.coalition).or_default().push(member);
        }
        let mut by_pid = BTreeMap::new();
        for group in groups.values().filter(|group| group.len() > 1) {
            let Some(path) = leader(group).and_then(&path_of) else {
                continue;
            };
            for member in group {
                by_pid.insert(member.pid, vec![path.clone()]);
            }
        }
        Self { by_pid }
    }
}

/// One process and the resource coalition it is in (macOS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoalitionMember {
    pub pid: u32,
    pub parent: Option<u32>,
    /// The id of its resource coalition.
    pub coalition: u64,
}

/// The leader of one coalition: the lowest PID among the members whose parent
/// is not a member, so an app leads the helpers it started.
fn leader(group: &[&CoalitionMember]) -> Option<u32> {
    let inside = |pid: Option<u32>| pid.is_some_and(|pid| group.iter().any(|m| m.pid == pid));
    group
        .iter()
        .filter(|member| !inside(member.parent))
        .map(|member| member.pid)
        .min()
}

/// The services of this machine now. `processes` are the `(pid, parent)` pairs
/// of the process table: macOS reads the coalition of each; Windows asks the
/// service manager and needs none of them.
pub fn read(processes: &[(u32, Option<u32>)]) -> Known<Services> {
    native::read(processes)
}

/// One call of a list that the system gives in batches.
#[cfg(any(windows, test))]
enum Batch<T> {
    Last(Vec<T>),
    /// Not the last: the next call goes on after it.
    More(Vec<T>),
    Failed,
}

/// Every entry of the calls of `next`, in order, up to the last batch. `None`
/// when a call fails, a batch that is not the last is empty, or `most` calls
/// give no last batch.
#[cfg(any(windows, test))]
fn all_batches<T>(most: usize, mut next: impl FnMut() -> Batch<T>) -> Option<Vec<T>> {
    let mut all = Vec::new();
    for _ in 0..most {
        match next() {
            Batch::Last(entries) => {
                all.extend(entries);
                return Some(all);
            }
            Batch::More(entries) if !entries.is_empty() => all.extend(entries),
            Batch::More(_) | Batch::Failed => return None,
        }
    }
    None
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_MORE_DATA};
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW, ENUM_SERVICE_STATUS_PROCESSW,
        SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE,
        SERVICE_WIN32,
    };

    use super::{all_batches, Batch, Services};
    use crate::{Known, Unknown};

    /// The most one call of `EnumServicesStatusExW` returns: 256 KB, as `u64`s.
    const BATCH_UNITS: usize = 256 * 1024 / 8;
    /// The most calls of one read: far more than any machine's services need.
    const MOST_CALLS: usize = 64;

    pub(super) fn read(_processes: &[(u32, Option<u32>)]) -> Known<Services> {
        let manager = Manager::open()?;
        let mut buffer = vec![0u64; BATCH_UNITS];
        let mut resume = 0u32;
        let entries = all_batches(MOST_CALLS, || enumerate(&manager, &mut buffer, &mut resume));
        entries.map(Services::windows).ok_or(Unknown::Failed)
    }

    /// One call of `EnumServicesStatusExW` into `buffer`, from `resume` on.
    #[expect(unsafe_code, reason = "FFI: EnumServicesStatusExW")]
    fn enumerate(manager: &Manager, buffer: &mut [u64], resume: &mut u32) -> Batch<(u32, String)> {
        let size = u32::try_from(size_of_val(buffer)).unwrap_or(u32::MAX);
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: `buffer` holds `size` writable bytes, aligned for the entries; every
        // out pointer is to a live `u32`; a null group name lists every group.
        let done = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                buffer.as_mut_ptr().cast(),
                size,
                &raw mut needed,
                &raw mut count,
                resume,
                std::ptr::null(),
            )
        };
        // SAFETY: reads the error of the call above on this thread.
        let more = done == 0 && unsafe { GetLastError() } == ERROR_MORE_DATA;
        match (done != 0, more) {
            (true, _) => Batch::Last(entries(buffer, count)),
            (false, true) => Batch::More(entries(buffer, count)),
            (false, false) => Batch::Failed,
        }
    }

    /// The `(pid, service name)` of the first `count` entries of `buffer`.
    #[expect(unsafe_code, reason = "FFI: the entries EnumServicesStatusExW wrote")]
    fn entries(buffer: &[u64], count: u32) -> Vec<(u32, String)> {
        let count = usize::try_from(count).unwrap_or(0);
        // SAFETY: the call wrote `count` entries at the start of `buffer`, which
        // lives for this function; their strings point inside the same buffer.
        let rows = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count,
            )
        };
        rows.iter()
            .map(|row| {
                (
                    row.ServiceStatusProcess.dwProcessId,
                    text(row.lpServiceName),
                )
            })
            .collect()
    }

    /// The text of a NUL-terminated UTF-16 string inside the buffer of `entries`.
    #[expect(unsafe_code, reason = "FFI: a string EnumServicesStatusExW wrote")]
    fn text(wide: *const u16) -> String {
        if wide.is_null() {
            return String::new();
        }
        let mut len = 0;
        // SAFETY: the string ends with a NUL inside the buffer, so every unit
        // up to it is readable, and `len` units are.
        let units = unsafe {
            while *wide.add(len) != 0 {
                len += 1;
            }
            std::slice::from_raw_parts(wide, len)
        };
        String::from_utf16_lossy(units)
    }

    /// The service manager, closed on every return path.
    struct Manager(SC_HANDLE);

    impl Manager {
        #[expect(unsafe_code, reason = "FFI: OpenSCManagerW")]
        fn open() -> Known<Self> {
            // SAFETY: null names ask for the local machine and its active database.
            let handle = unsafe {
                OpenSCManagerW(
                    std::ptr::null(),
                    std::ptr::null(),
                    SC_MANAGER_ENUMERATE_SERVICE,
                )
            };
            if handle.is_null() {
                return Err(Unknown::NotAllowed);
            }
            Ok(Self(handle))
        }
    }

    impl Drop for Manager {
        #[expect(unsafe_code, reason = "FFI: CloseServiceHandle")]
        fn drop(&mut self) {
            // SAFETY: the handle came from OpenSCManagerW and is closed once. A
            // failed close leaks one handle; there is nothing to report it to.
            unsafe { CloseServiceHandle(self.0) };
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::{CoalitionMember, Services};
    use crate::{Known, Unknown};

    /// `PROC_PIDCOALITIONINFO` of `<sys/proc_info.h>`; not in the `libc` crate.
    const PROC_PIDCOALITIONINFO: libc::c_int = 20;

    /// `struct proc_pidcoalitioninfo`: one id per coalition type; index 0 is the resource one.
    #[repr(C)]
    #[derive(Default)]
    struct CoalitionInfo {
        coalition_id: [u64; 2],
        _reserved: [u64; 3],
    }

    pub(super) fn read(processes: &[(u32, Option<u32>)]) -> Known<Services> {
        let members: Vec<CoalitionMember> = processes
            .iter()
            .filter_map(|&(pid, parent)| {
                let coalition = coalition_of(pid)?;
                Some(CoalitionMember {
                    pid,
                    parent,
                    coalition,
                })
            })
            .collect();
        if members.is_empty() && !processes.is_empty() {
            return Err(Unknown::Failed);
        }
        Ok(Services::coalitions(&members, path_of))
    }

    /// The resource coalition of `pid`; any user may read it.
    #[expect(unsafe_code, reason = "FFI: proc_pidinfo")]
    fn coalition_of(pid: u32) -> Option<u64> {
        let mut info = CoalitionInfo::default();
        let size = libc::c_int::try_from(size_of::<CoalitionInfo>()).ok()?;
        let pid = libc::c_int::try_from(pid).ok()?;
        // SAFETY: `info` is a writable struct of `size` bytes, the size passed.
        let written = unsafe {
            libc::proc_pidinfo(pid, PROC_PIDCOALITIONINFO, 0, (&raw mut info).cast(), size)
        };
        (written == size).then_some(info.coalition_id[0])
    }

    /// The executable path of `pid`; any user may read it.
    #[expect(unsafe_code, reason = "FFI: proc_pidpath")]
    fn path_of(pid: u32) -> Option<String> {
        let mut buffer = vec![0u8; usize::try_from(libc::PROC_PIDPATHINFO_MAXSIZE).ok()?];
        let size = u32::try_from(buffer.len()).ok()?;
        let pid = libc::c_int::try_from(pid).ok()?;
        // SAFETY: `buffer` holds `size` writable bytes, the size passed.
        let written = unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), size) };
        let used = usize::try_from(written).ok().filter(|used| *used > 0)?;
        Some(String::from_utf8_lossy(buffer.get(..used)?).into_owned())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    use super::Services;
    use crate::{Known, Unknown};

    pub(super) fn read(_processes: &[(u32, Option<u32>)]) -> Known<Services> {
        Err(Unknown::NotSupported)
    }
}

#[cfg(test)]
mod tests {
    use super::{all_batches, Batch};

    #[test]
    fn the_batches_of_a_list_are_joined_up_to_the_last() {
        let mut calls = vec![
            Batch::More(vec![1, 2]),
            Batch::More(vec![3]),
            Batch::Last(vec![4]),
        ]
        .into_iter();
        let all = all_batches(8, || calls.next().unwrap_or(Batch::Failed));
        assert_eq!(all, Some(vec![1, 2, 3, 4]));

        assert_eq!(
            all_batches(8, || Batch::More(vec![0])),
            None,
            "no last batch"
        );
        assert_eq!(
            all_batches(8, || Batch::<u32>::More(Vec::new())),
            None,
            "no progress"
        );
        let mut failing = vec![Batch::More(vec![1]), Batch::Failed].into_iter();
        let failed = all_batches(8, || failing.next().unwrap_or(Batch::Failed));
        assert_eq!(failed, None, "a failed call");
    }
}

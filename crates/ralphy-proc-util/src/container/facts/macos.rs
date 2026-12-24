//! The facts of a process on macOS, from `proc_pidinfo`. A process of another
//! user, or one that has ended, gives unknown facts.

use std::collections::HashMap;

use crate::process::{macos, ProcessFacts, StartTime};

/// The facts of `pid`: every one `None` when the process has ended.
/// Commit is unknown: macOS has no private commit charge per process.
pub fn process_facts(pid: u32) -> ProcessFacts {
    let Some(entry) = macos::task_entry(pid) else {
        return ProcessFacts::unknown(pid);
    };
    ProcessFacts {
        pid,
        created: entry.start.and_then(StartTime::unix_ms),
        start: entry.start,
        exe: crate::pid::exe_of_pid(pid),
        parent: entry.parent,
        memory: entry.memory,
        commit: None,
        cpu_ms: entry.cpu_ms,
    }
}

/// The parent of each of `pids` that is still alive.
pub fn parents(pids: &[u32]) -> HashMap<u32, u32> {
    pids.iter()
        .filter_map(|&pid| {
            let info = macos::pid_info::<libc::proc_taskallinfo>(pid)?;
            Some((pid, info.pbsd.pbi_ppid))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_facts_of_this_process_are_known_and_a_dead_ones_are_not() {
        let me = process_facts(std::process::id());
        let exe = std::env::current_exe().expect("current_exe");
        // The kernel names the real path: `/tmp` is a link to `/private/tmp`.
        assert_eq!(
            me.exe,
            Some(std::fs::canonicalize(exe).expect("canonical path"))
        );
        assert_eq!(me.parent, Some(std::os::unix::process::parent_id()));
        assert!(me.memory.is_some_and(|bytes| bytes > 1 << 20), "{me:?}");
        assert!(me.cpu_ms.is_some(), "{me:?}");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_millis();
        let created = u128::from(me.created.expect("a creation time"));
        assert!(created <= now_ms && now_ms - created < 3_600_000, "{me:?}");

        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("spawn true");
        let pid = child.id();
        child.wait().expect("wait for true");
        assert_eq!(process_facts(pid), ProcessFacts::unknown(pid));
    }
}

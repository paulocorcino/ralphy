//! The parsers of the Linux `/proc` files the process table reads. Free of
//! `cfg`, so the tests run on every platform.

/// The fields of one `/proc/<pid>/stat` line that the registry reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProcStat {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    /// The process group.
    pub(crate) group: u32,
    /// The session.
    pub(crate) session: u32,
    /// Whether the process has ended and waits for its parent to reap it.
    pub(crate) zombie: bool,
    /// The start time, in clock ticks after boot.
    pub(crate) start_ticks: u64,
    /// User and kernel CPU time, in clock ticks.
    pub(crate) cpu_ticks: u64,
}

/// Parses `/proc/<pid>/stat`. The `comm` field may hold spaces and `)`, so the
/// fields after it start after the last `)` of the line.
pub(crate) fn parse_stat(line: &str) -> Option<ProcStat> {
    let (head, tail) = line.trim_end().rsplit_once(')')?;
    let pid = head.split_once('(')?.0.trim().parse().ok()?;
    // Field 3 of proc(5), the state, is index 0 here.
    let fields: Vec<&str> = tail.split_ascii_whitespace().collect();
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    let pid_at = |index: usize| fields.get(index)?.parse::<u32>().ok();
    Some(ProcStat {
        pid,
        parent: pid_at(1)?,
        group: pid_at(2)?,
        session: pid_at(3)?,
        zombie: *fields.first()? == "Z",
        start_ticks: number(19)?,
        cpu_ticks: number(11)?.checked_add(number(12)?)?,
    })
}

/// The `comm` field of a `/proc/<pid>/stat` line: the name, cut by the kernel
/// to 15 bytes, between the first `(` and the last `)`.
pub(crate) fn stat_name(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once('(')?;
    Some(rest.rsplit_once(')')?.0)
}

/// The bytes read and written through system calls, from the `rchar` and
/// `wchar` lines of `/proc/<pid>/io`.
pub(crate) fn io_bytes(io: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        let value = io
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
        value.trim().parse::<u64>().ok()
    };
    Some((field("rchar")?, field("wchar")?))
}

/// The resident memory in bytes, from the `VmRSS` line of `/proc/<pid>/status`.
pub(crate) fn vm_rss_bytes(status: &str) -> Option<u64> {
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

/// The boot time in Unix seconds, from the `btime` line of `/proc/stat`.
pub(crate) fn boot_time_s(proc_stat: &str) -> Option<u64> {
    let line = proc_stat.lines().find_map(|l| l.strip_prefix("btime "))?;
    line.trim().parse().ok()
}

/// Clock ticks turned to milliseconds, at `ticks_per_s` ticks a second.
pub(crate) fn ticks_to_ms(ticks: u64, ticks_per_s: u64) -> Option<u64> {
    ticks.checked_mul(1000)?.checked_div(ticks_per_s)
}

/// The start time of a process in Unix milliseconds.
pub(crate) fn start_ms(start_ticks: u64, boot_s: u64, ticks_per_s: u64) -> Option<u64> {
    boot_s
        .checked_mul(1000)?
        .checked_add(ticks_to_ms(start_ticks, ticks_per_s)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stat_parser_reads_a_comm_with_a_parenthesis() {
        let stat = parse_stat(include_str!("../../tests/fixtures/proc_stat_paren.txt")).unwrap();
        assert_eq!(stat.pid, 4321);
        assert_eq!(stat.parent, 1234);
        assert_eq!(stat.group, 4321);
        assert_eq!(stat.session, 5555);
        assert_eq!(stat.start_ticks, 123_456);
        assert_eq!(stat.cpu_ticks, 10);
    }

    #[test]
    fn the_stat_parser_reads_a_plain_line() {
        let stat = parse_stat(include_str!("../../tests/fixtures/proc_stat_plain.txt")).unwrap();
        assert_eq!(
            (
                stat.pid,
                stat.parent,
                stat.session,
                stat.start_ticks,
                stat.cpu_ticks
            ),
            (1234, 1, 1234, 98_765, 200)
        );
        assert_eq!(parse_stat("1234 (bash) S 1"), None);
    }

    #[test]
    fn status_and_boot_time_lines_are_read() {
        let status = "Name:\tbash\nVmPeak:\t  9000 kB\nVmRSS:\t    3264 kB\n";
        assert_eq!(vm_rss_bytes(status), Some(3264 * 1024));
        assert_eq!(vm_rss_bytes("Name:\tkthreadd\n"), None);
        assert_eq!(
            boot_time_s("cpu 1 2 3\nbtime 1700000000\n"),
            Some(1_700_000_000)
        );
        assert_eq!(start_ms(250, 1_700_000_000, 100), Some(1_700_000_002_500));
        assert_eq!(ticks_to_ms(5, 0), None);
    }
}

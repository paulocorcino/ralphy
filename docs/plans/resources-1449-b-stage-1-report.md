# Stage 1 — StartTime and the Windows process-table reader — Post-stage report

**Backlog items:** #1451
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-b.md

## Files changed

- `crates/ralphy-proc-util/src/process.rs` (new): `StartTime` (`from_stored`, `stored`,
  `unix_ms` per platform), `IoCounters`, `ProcessEntry`, `ProcessFacts` (moved here, gains
  `start`), `table()` (Windows; `Unsupported` elsewhere until stage 2), `start_time()` (the
  Windows, Linux and macOS bodies that were in `pid::process_created`), and the Linux
  `clock_ticks` (moved from `container/facts.rs`).
- `crates/ralphy-proc-util/src/process/windows_buffer.rs` (new): pure parser of a
  64-bit `SYSTEM_PROCESS_INFORMATION` buffer plus the address it was read at; stops at the
  last whole entry.
- `crates/ralphy-proc-util/src/process/windows.rs` (new): `NtQuerySystemInformation` with
  one kept, growing `Vec<u64>` buffer (512 KiB first, grows to the size the kernel asks
  for plus 32 KiB, at most 8 calls), and `start_time` (`OpenProcess` + `GetProcessTimes`,
  the same call and value as the old `pid::process_created`).
- `crates/ralphy-proc-util/src/process/tests.rs` (new): C1.1–C1.5.
- `crates/ralphy-proc-util/tests/fixtures/windows_process_table.bin` (new, 1,123,432 bytes):
  8-byte little-endian base address `0x23335769040`, then the 1,123,424-byte buffer.
- `crates/ralphy-proc-util/src/container.rs`: the `ProcessFacts` struct leaves;
  `pub use crate::process::ProcessFacts;`.
- `crates/ralphy-proc-util/src/container/facts.rs`: the Windows `snapshot` Toolhelp walk is
  gone; Windows `parents` filters `process::table()`; Windows `process_facts` fills `start`
  and derives `created` from `StartTime::unix_ms`; Linux `process_facts` fills `start`;
  `clock_ticks` moved to `process`.
- `crates/ralphy-proc-util/src/pid.rs`: `process_created` is one function on every
  platform, `start_time(pid).map(StartTime::stored)`.
- `crates/ralphy-proc-util/src/lib.rs`: `pub mod process;`; `kill_tree_windows` takes its
  `(pid, parent)` pairs from `process::table()` (494 → 477 lines); a table read error is
  logged with `tracing::warn!` and ends nothing, as the failed snapshot did.
- `crates/ralphy-proc-util/Cargo.toml`: `Wdk_System_SystemInformation` in,
  `Win32_System_Diagnostics_ToolHelp` out; `workspace = true` kept.
- `docs/research/host-resources-0107/windows.md` §8: the MEASURED line of `process::table()`.

## Gate results

- `cargo clippy -p ralphy-proc-util --locked --all-targets -- -D warnings`: pass.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-proc-util --locked --all-targets
  -- -D warnings` (`CARGO_TARGET_DIR=target/mac-clippy`): pass.
- `cargo nextest run -p ralphy-proc-util --locked --retries 2`: 111 passed, 3 skipped, no retry.
- `cargo check --workspace --locked --all-targets`: pass.
- `xtask complexity --check --base main`: pass; `xtask oversized --check`: pass.
- `jscpd` on `crates/ralphy-proc-util/src`: 0 clones.
- `gate --fast` runs in the verify script after the commit.

## Acceptance criteria audit

- [x] C1.1 the recorded buffer parses to 519 processes; pid 60020 has parent 23288, name
  `ralphy_proc_util-33615d4021d1b053.exe` and start `134424681292733451`.
- [x] C1.2 the buffer cut 100 bytes into its third entry (offset 34464) gives 2 entries.
- [x] C1.3 `process::start_time`, `process_facts(..).start` and the `table()` entry agree.
- [x] C1.4 `stored / 10_000 - 11_644_473_600_000 == unix_ms()`, the start is less than one
  hour old, and `process_created == start_time.map(stored)`.
- [x] C1.5 `table()` lists this process with its file name and a parent that is in the
  same table and started no later.
- [x] C1.6 no `CreateToolhelp32Snapshot` in `crates/ralphy-proc-util/src`.
- [x] C1.7, C1.8 the existing tests pass.
- [x] C1.9 the MEASURED line is in `windows.md` §8.

Red, each alone (run with the crate's process, tree, pid and facts tests; only the named
test failed):

- `process/windows_buffer.rs`: skip an entry whose name an earlier entry has → fails C1.1.
- `process/windows_buffer.rs`: read a short tail as a zero-filled entry → fails C1.2.
- `container/facts.rs`: `StartTime::from_stored(ticks(t[0]) + 1)` → fails C1.3.
- `process.rs`: Windows `unix_ms` divides by 1,000 → fails C1.4.
- `process/windows.rs`: hand the parser `base_of(&buf) + 2` → fails C1.5.

## Deviations from plan

Files outside the list, each a consequence with no design choice:

- `crates/ralphy-proc-util/src/container/facts/macos.rs`: its `ProcessFacts` literal gets the
  new `start` field (microseconds, the unit of `start_time` on macOS); the build demands it.
- `crates/ralphy-proc-util/src/container/stat.rs`: `boot_time_s` and `start_ms` go from
  `pub(super)` to `pub(crate)`, for the Linux `StartTime::unix_ms`.
- `docs/research/host-resources-0107/windows.md`: the MEASURED line that order step 6 and
  C1.9 name.
- `docs/plans/resources-1449-b-stage-1-report.md`: this report.

Other deviations:

- Throwaway tests, run once and never committed (parent ruling; `IGNORED_TESTS` stays 15):
  the fixture recorder (step 1) and the timing probe (step 6) were deleted before the commit.
- C1.3 and C1.5 (and C1.4, which reads the Windows unit) are `#[cfg(windows)]`: `table()`
  has no Linux or macOS reader until stage 2, which can lift the cfg on C1.3 and C1.5.
- The red for "no module" in step 2 was seen with a parser stub returning no entry, since
  the module had to exist to record the fixture. C1.4 passed at once because `start_time`
  was written for the recorder; its red is the mutation above.
- `process::start_time` on Windows keeps `OpenProcess` + `GetProcessTimes` (not a table
  read), so `process_created` keeps its values and its cost; the table gives the same
  `FILETIME` (C1.3).

## Decisions

- `ProcessEntry.parent` is `Option<u32>`, not `u32`. Rejected `u32`: the macOS reader of
  stage 2 must give an entry with every refused fact unknown, and a parent of 0 would be a
  false fact (ADR-0088 D12).
- The Windows buffer is one `static Mutex<Vec<u64>>`, kept between calls. Rejected a
  thread-local buffer: each sampler thread would keep its own 1.1 MiB copy.

## Surprises / notes

- Fixture recorded on this machine on 2026-12-22: 519 processes, 1,123,424 bytes. The
  recording process was the last entry of its table (offset 1,122,320); a C1.1 mutation that
  drops the last entry also failed C1.5 on the live table, so another mutation was used.
- The fixture holds the names of the processes that ran on this machine at that time,
  and the thread entries of each.
- MEASURED: `process::table()` in release, the median of 20 reads after one warm-up:
  7.3–7.4 ms for 515–517 processes (three runs; min 6.7 ms, max 9.1 ms).
- For stage 2: the Linux `StartTime::unix_ms` reads `btime` at each call, without the
  `Seen` pinning that `ProcessFacts.created` keeps; `ProcessEntry.parent` is optional.

# Stage 2 — The Linux and macOS readers, the walks become callers, and two ratchets — Post-stage report

**Backlog items:** #1451
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-b.md

## Files changed

- `crates/ralphy-proc-util/src/process.rs`: `table()` dispatches to `proc_dir::table` at
  `PROC` (`"/proc"`) on Linux and to `macos::table` on macOS; `Unsupported` stays only for
  other platforms. `start_time` on Linux reads `proc_dir::stat`, on macOS `macos::start_time`.
  `IoCounters.other_bytes` is `Option<u64>`. Modules `proc_dir` and `macos` (`pub(crate)`,
  compiled on every platform) and the test module `unix_tests`.
- `crates/ralphy-proc-util/src/process/proc_dir.rs` (new, no cfg): `table(root, ticks_per_s)`,
  `stats(root)`, `entry(root, pid, ticks_per_s)`, `stat(root, pid)`; pids are the numeric
  entries of `root`, sorted.
- `crates/ralphy-proc-util/src/process/macos.rs` (new): pure `RawTask`, `RawTaskInfo`,
  `entry_from_raw`, `start_of`, `ticks_to_ms(ticks, timebase)`, `name_of`; behind
  `cfg(target_os = "macos")`: `pid_info::<T: Flavor>` (one `proc_pidinfo` call site for
  `proc_bsdinfo`, `proc_bsdshortinfo`, `proc_taskallinfo`), `table` (`proc_listallpids`,
  then task info, else the short BSD info for the parent), `task_entry`, `start_time`,
  `timebase` (moved from `container/facts/macos.rs` with its test).
- `crates/ralphy-proc-util/src/process/unix_tests.rs` (new): C2.1–C2.3.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/` (new): `stat` (with `btime`), pids 1
  (`initd`, no `io` file), 412 (`shell`), 977 (`worker (2)`), and `net/dev`, which is no
  process. Written by hand from proc(5); the names are made up.
- `crates/ralphy-proc-util/src/container/stat.rs`: `stat_name` (the `comm` field) and
  `io_bytes` (`rchar`, `wchar`); the `ProcStat` fields and `vm_rss_bytes`, `ticks_to_ms`
  are `pub(crate)`.
- `crates/ralphy-proc-util/src/container/facts.rs`: Linux `process_facts` reads
  `proc_dir::entry` and `parents` reads `proc_dir::stat`; `Seen` stays in the Linux module
  and its live check reads `proc_dir::stat`.
- `crates/ralphy-proc-util/src/container/facts/macos.rs`: `process_facts` from
  `macos::task_entry`, `created` from `StartTime::unix_ms`; `parents` through
  `macos::pid_info`; `task_all_info`, `ticks_to_ms`, `timebase` moved out.
- `crates/ralphy-proc-util/src/container/group.rs`: Linux `session_of` filters
  `proc_dir::stats` at `PROC`; macOS `session_of` filters `process::table()` by `getsid`,
  and `live_member` reads `macos::pid_info::<proc_bsdinfo>` and keeps this user's
  processes; `own_pids` (`proc_listpids`) is gone.
- `crates/xtask/tests/ratchets/process_walk.rs` (new): the walk ratchet (C2.4), its scan test
  (C2.5), the command-line ratchet (C2.6) and its scan test (C2.7).
- `crates/xtask/tests/ratchets/main.rs`: `mod process_walk;`.
- `changelog.d/1451.md` (new): `kind: internal`.

## Gate results

- `cargo clippy -p ralphy-proc-util --locked --all-targets -- -D warnings`: pass.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-proc-util --locked --all-targets
  -- -D warnings` (`CARGO_TARGET_DIR=target/mac-clippy`): pass.
- `cargo-zigbuild clippy --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets
  --all-features -- -D warnings` (`target/linux-clippy`): pass.
- `cargo nextest run -p ralphy-proc-util --locked --retries 2`: 114 passed, 3 skipped, no retry.
- `cargo nextest run -p xtask --locked --retries 2`: 304 passed, no retry.
- `xtask oversized --check`, `xtask complexity --check --base main`,
  `xtask changelog --check`, `cargo fmt --check`: pass.
- `gate --fast` runs in the verify script after the commit. Its first run failed `clippy`,
  `clippy-linux` and `lint-added` on three pedantic lints in `process_walk.rs` (a
  case-sensitive `.rs` test, two `assert!(..is_empty())`), which the clippy of
  `ralphy-proc-util` alone did not see; fixed in the same commit.

## Acceptance criteria audit

- [x] C2.1 the recorded tree gives pids 1, 412, 977 with parent, name (`worker (2)` keeps its
  parenthesis), start ticks, resident memory and CPU ms; commit is unknown; the worker's
  start with `btime` is `1_769_905_234_560` ms.
- [x] C2.2 pid 1 has no `io` file and gives `io: None`; pid 412 gives `rchar`/`wchar` and
  `other_bytes: None`.
- [x] C2.3 a raw task with no task info gives pid and parent, every other fact `None`.
- [x] C2.4 no production source outside `ralphy-proc-util/src/process{.rs,/}` names
  `CreateToolhelp32Snapshot`, `NtQuerySystemInformation`, `EnumProcesses`,
  `read_dir("/proc")`, `proc_listpids` or `proc_listallpids`.
- [x] C2.5, C2.7 the scans find each word in a planted text; the walk scan skips a
  `#[cfg(test)]` module.
- [x] C2.6 none of the four words is in the `process` module (`ralphy-machine` does not
  exist yet; the scan reads it once it does).
- [x] C2.8 no `read_dir("/proc")` in `container/group.rs`.

Red, each alone (C2.1–C2.3 run with every `process::`, `stat::` and `facts::` test; the
ratchets with every `process_walk` test; only the named test failed):

- `container/stat.rs`: `stat_name` cuts at the first `)` → fails C2.1.
- `process/proc_dir.rs`: an unreadable `io` gives zero counters → fails C2.2.
- `process/macos.rs`: a refused task gets `memory: Some(0)` → fails C2.3.
- `container/group.rs`: the `HEAD` version (its `read_dir("/proc")` walk) → fails C2.4.
- `process_walk.rs`: `walks` reads the whole text, not `production(text)` → fails C2.5.
- `process/proc_dir.rs`: read `dir.join("cmdline")` → fails C2.6.
- `process_walk.rs`: the word pattern without `\b` → fails C2.7.

C2.1–C2.3 were also seen red against stubs (empty table, unknown entry) before the readers.

## Deviations from plan

Files outside the list, each a consequence:

- `crates/ralphy-proc-util/src/process/tests.rs`: `#[cfg(windows)]` dropped from C1.3,
  C1.5 and `this_entry` (parent note). C1.5 compares the name exactly on Windows; on Linux
  and macOS the kernel keeps only the first 15 (`comm`) or 31 (`pbi_name`) bytes, so there
  it checks that the name has at least 15 bytes and starts the file name.
- `crates/ralphy-proc-util/src/process/windows_buffer.rs`: `other_bytes: Some(..)`, which
  the type change of `IoCounters.other_bytes` (Decisions) demands.
- `docs/plans/resources-1449-b-stage-2-report.md`: this report.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/1/stat`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/1/status`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/412/io`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/412/stat`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/412/status`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/977/io`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/977/stat`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/977/status`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.
- `crates/ralphy-proc-util/tests/fixtures/proc_tree/net/dev`: a file of the listed fixture tree; the
  verify script's glob `proc_tree/**` matches only the top level, so each is listed here.

Other deviations:

- `stat.rs` stays under `container/` (the plan allowed a move; nothing needed it).
- Linux `process_facts` now reads `/proc/<pid>/io` too, through the same `entry`.
- C1.3 and C1.5 now run on Linux and macOS but were not run there (no Linux or macOS suite
  here; manual verification below).

## Decisions

- `IoCounters.other_bytes` is `Option<u64>`. Rejected `u64` with 0 on Linux: Linux counts no
  other-operation bytes, and an unknown fact is never 0 (ADR-0088 D12).
- Linux read and write bytes are `rchar` and `wchar`. Rejected `read_bytes`/`write_bytes`:
  they count only storage I/O, while the Windows transfer counts count every read and write
  call, as `rchar`/`wchar` do.
- Linux `session_of` filters `proc_dir::stats`, the `stat` lines of the same `/proc` walk.
  Rejected filtering `process::table()`: an entry has no session, group or zombie state, and
  adding them would put Linux-only fields in the cross-platform `ProcessEntry`.
- macOS `session_of` keeps only this user's processes (`pbi_uid == geteuid()`), as
  `proc_listpids(PROC_UID_ONLY)` did. Rejected keeping every process of the session: the
  daemon cannot signal another user's process, and `members()` would change.
- macOS `pid_info` is generic over a `Flavor` trait implemented for the three records it
  reads. Rejected a plain generic `T`: `assume_init` is sound only for plain C structs of
  integers, so the set is closed by the trait.
- A macOS process without task info gives pid and parent only (C2.3). The short BSD info
  could give a 16-byte name too; not read here.

## Surprises / notes

- Manual verification is still open: on the operator's Mac, `cargo nextest run -p
  ralphy-proc-util` (with C1.3 and C1.5 now on every platform), and the same suite in WSL or
  on the Ubuntu peer; or the release workflow run of End-to-end.
- On macOS, `the_table_lists_this_process` needs the nextest parent in the table with task
  info: it runs as the same user, so it has it.
- Noticed, not touched: `PROC_PIDT_SHORTBSDINFO` gives the name of any process
  (`docs/research/host-resources-0107/macos.md` §0); phase G may read it for another user's
  processes.

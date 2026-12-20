# Stage 3 — ralphy-proc-util: the cgroup leaf and the process-group container — Post-stage report

**Backlog items:** ADR-0088 D2, D5, D6, D12
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-proc-util/src/container.rs` — `mod cgroup`, `mod group` (`cfg(unix)`), `mod stat`
  (`expect(dead_code)` off Linux outside tests); re-exports `apply, enter, prepare_steps, unit_dir,
  Leaf, Step` (every platform), `ProcessGroup` (unix), `become_subreaper` (Linux); the `Container`
  enum (`Job` windows, `Cgroup(Leaf)` Linux, `ProcessGroup` unix) with `mode`, `members`, `totals`, `end`.
- `crates/ralphy-proc-util/src/container/cgroup.rs` (new, no `cfg`) — `unit_dir`, `Step`
  (`MakeDir`, `Write { file, text }`), `prepare_steps`, `apply` (anyhow; context `make <dir>` /
  `write <file>`), `enter`, `Leaf::{make, dir, members, populated, totals, end, remove}`; 8 tests.
- `crates/ralphy-proc-util/src/container/group.rs` (new, `cfg(unix)`) — `ProcessGroup::{new, leader,
  members, totals, end}`; `become_subreaper` (Linux, `prctl`); `members_of` from `/proc/*/stat`
  (Linux), `proc_listpids(PROC_PGRP_ONLY)` (macOS), `Unsupported` elsewhere.
- `crates/ralphy-proc-util/src/container/stat.rs` (new, no `cfg`) — `ProcStat`, `parse_stat`,
  `vm_rss_bytes`, `boot_time_s`, `ticks_to_ms`, `start_ms`; 3 tests.
- `crates/ralphy-proc-util/src/container/facts.rs` — `mod linux`: `process_facts` (stat, `VmRSS`,
  `exe` link, `btime` + `_SC_CLK_TCK`), `parents`; the unknown fallback now only off Windows and
  Linux; `parents_names_the_parent_of_this_process` also runs on Linux.
- `crates/ralphy-proc-util/tests/fixtures/proc_stat_plain.txt`, `proc_stat_paren.txt` (new) — one
  `bash` line, one with `comm` = `a b) c`.

## Gate results

- `cargo fmt --all --check`: pass.
- `cargo clippy --locked -p ralphy-proc-util --all-targets --all-features -- -D warnings`: pass.
- `cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings`: pass.
- `cargo run -q -p xtask -- oversized --check`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass; no new function at 7+.
- `cargo nextest run --locked -p ralphy-proc-util --no-fail-fast`: 97 passed, 3 skipped.

## Acceptance criteria audit

- [x] C3.1 `the_cgroup_steps_run_in_the_fixed_order` — pass.
- [x] C3.2 `prepare_writes_the_pid_then_the_controllers` — pass.
- [x] C3.3 `a_leaf_reads_cpu_and_memory_from_its_files` — pass.
- [x] C3.4 `a_missing_cgroup_file_reads_as_unknown` — pass.
- [x] C3.5 `a_failed_cgroup_step_names_its_file` — pass.
- [x] C3.6 `ending_a_leaf_writes_cgroup_kill` — pass.
- [x] C3.7 `the_stat_parser_reads_a_comm_with_a_parenthesis` — pass.
- [x] C3.8 `unit_dir_follows_the_self_cgroup_line` — pass.
- [x] C3.9 Linux clippy — pass.

Red, each mutation alone: the PID write and the controllers swapped in `prepare_steps` fails C3.1
(and C3.5, which also checks that no step after the failed one ran); `Step::run` writing `text`
without its last `s` fails C3.2 only; memory read from `memory.max` fails C3.3 only; a missing
memory read as `Some(0)` fails C3.4 only; the write context removed fails C3.5 only; `cgroup.kill`
given `0` fails C3.6 only; `rsplit_once` → `split_once` fails C3.7 only; `0::` → `1::` fails C3.8 only.

## Decisions

- **`apply` returns `anyhow::Result`**, context `make <dir>` / `write <file>`, so the daemon's log
  line names the file (C3.5). Rejected: `io::Result` — an `io::Error` from a write carries no path.
- **`unit_dir` strips a trailing `/daemon`**: a daemon started by `ralphy daemon restart` from the
  old one is born in the `daemon` leaf, and its unit is the parent. The root cgroup (`0::/`) gives
  `None`.
- **A `MakeDir` step keeps a directory that exists** (a second daemon in the same unit).
- **`ProcessGroup::totals`** gives memory only, summed over the live members; CPU and I/O unknown,
  as D6's table says nothing counts an ended member. `ProcessGroup::end` reads `ESRCH` as done.
- **Linux `ProcessFacts`**: `commit` is unknown (no per-process commit charge); `parent` is filled
  (the stat line has it at no cost), unlike Windows.

## Deviations from plan

- Tests: two extra in `cgroup.rs` (`a_leaf_lists_its_members_and_whether_it_is_populated`) and two in
  `stat.rs` (`the_stat_parser_reads_a_plain_line`, `status_and_boot_time_lines_are_read`).
- C3.5 makes its step fail at the PID write (a directory where `daemon/cgroup.procs` goes) and also
  checks that the controllers step did not run.

## Surprises / notes

- The `libc` crate has no `PROC_PGRP_ONLY`; it is a local constant (2, from `libproc.h`). The macOS
  arm (`members_of`) is not type-checked on this machine (no Apple target installed); the release
  workflow's macOS run is its first build. Check it there.
- `group.rs`, `become_subreaper` and the Linux facts are only type-checked (Linux clippy); the
  Linux CI suite runs `parents_names_the_parent_of_this_process` against `/proc`.

## Noticed, not touched

- None.

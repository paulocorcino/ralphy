# Stage 1 — The ralphy-machine crate reads CPU and memory on three systems — Post-stage report

**Backlog items:** #1452 (crate part)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-c.md

## Files changed
- `crates/ralphy-machine/Cargo.toml` — new leaf crate: `libc` (macOS), `windows-sys` (workspace), dev `serde_json`.
- `crates/ralphy-machine/src/lib.rs` — `Reader` (`new`, `read(Parts) -> Reading`), `Parts`, `Reading`,
  `Known<T>`, `Unknown { NotAllowed, TimedOut, NotSupported, Failed }`, `Machine`, `describe()`.
- `crates/ralphy-machine/src/cpu.rs` — `CpuTimes`, `CpuSample`, `Cpu { busy, cores }`, `Cpu::first`,
  `Cpu::between`; the share is busy over total in hundredths of a percent, at most 100.
- `crates/ralphy-machine/src/memory.rs` — `Memory { used, total, commit, swap }` in bytes.
- `crates/ralphy-machine/src/parse.rs`, `parse/linux.rs` (`proc_stat`, `meminfo`, `mem_total`),
  `parse/windows.rs` (`MemoryStatus`, `PerformanceInfo`, `memory`, `cpu_times`), `parse/macos.rs`
  (`VmStatistics`, `SwapUsage`, `memory`, `cpu_times`) — pure, compiled on every system.
- `crates/ralphy-machine/src/sys.rs`, `sys/windows.rs` (`GetSystemTimes`, `NtQuerySystemInformation`,
  `GlobalMemoryStatusEx`, `GetPerformanceInfo`, `GetActiveProcessorCount`), `sys/linux.rs` (`/proc/stat`,
  `/proc/meminfo`), `sys/macos.rs` (`host_processor_info`, `host_statistics64`, `sysctlbyname`) — each behind
  `#[cfg]`, every FFI site with `#[expect(unsafe_code, reason)]` and `// SAFETY:`.
- `crates/ralphy-machine/tests/readings.rs` — C1.1–C1.5.
- `crates/ralphy-machine/tests/probe.rs` — the one ignored live probe `a_live_reading_has_cpu_and_memory`.
- `crates/ralphy-machine/tests/fixtures/{linux,macos,windows}/` — `proc_stat_a.txt`, `proc_stat_b.txt`,
  `meminfo.txt`, `macos/memory.json`, `windows/memory.json`.
- `Cargo.toml` — member `crates/ralphy-machine`; `ralphy-machine` in `[workspace.dependencies]`.
- `Cargo.lock` — the new package.
- `deny.toml` — `{ crate = "sysinfo", reason = ... }` in `[bans] deny`.
- `crates/xtask/tests/crate_dependencies.rs` — two rules in `forbidden_edges`, three rows in
  `each_forbidden_edge_is_reported`, a "graph lost ralphy-machine" guard, module doc line.
- `crates/xtask/tests/ratchets/machine_reads.rs` — new ratchet
  `the_machine_crate_spawns_nothing_and_reads_no_command_line`.
- `crates/xtask/tests/ratchets/main.rs` — `mod machine_reads;` and a doc line.
- `crates/xtask/tests/ratchets/skipped_tests.rs` — `IGNORED_TESTS` 15 → 16, the probe named.
- `docs/ARCHITECTURE.md` — the §5 row of `ralphy-machine` names its checks; "(planned)" dropped.

## Gate results
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 7 run, 7 passed, 1 skipped (the probe).
- `cargo nextest run -p xtask --locked --retries 2`: 301 run, 301 passed.
- `cargo deny check bans`: bans ok.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings`
  (`CARGO_TARGET_DIR=target/mac-clippy`): exit 0, after two fixes (`similar_names`, `chunks_exact_to_as_chunks`).
- `gate --fast` before the commit: every row ok except `lint-added` (one `indexing_slicing` site in
  `parse/linux.rs`), fixed; `python docs/lint/gate.py added --base main` then gave 0 sites.
- Probe on Windows (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`), 12 logical CPUs:

```text
Machine { logical_cpus: Ok(12), memory_total: Ok(34276052992) }
Reading { at_ms: 1797954273660, cpu: Ok(Cpu { busy: None, cores: [None, None, None, None, None, None, None, None, None, None, None, None] }), memory: Ok(Memory { used: 26258554880, total: 34276052992, commit: Some((46210695168, 61119598592)), swap: None }) }
Reading { at_ms: 1797954274660, cpu: Ok(Cpu { busy: Some(26.43), cores: [Some(25.0), Some(7.81), Some(15.62), Some(3.12), Some(31.25), Some(51.56), Some(18.75), Some(25.0), Some(18.75), Some(64.06), Some(15.62), Some(40.62)] }), memory: Ok(Memory { used: 26253791232, total: 34276052992, commit: Some((46218014720, 61119598592)), swap: None }) }
test result: ok. 1 passed
```

## Acceptance criteria audit
- C1.1 `linux_cpu_busy_share_of_two_readings`: pass (25.0 % total, core 2 100.0 %).
- C1.2 `windows_memory_and_commit_from_recorded_values`: pass.
- C1.3 `meminfo_without_available_is_unknown`: pass (the WSL fixture parses; without `MemAvailable` it is
  `Err(Unknown::Failed)`).
- C1.4 `macos_memory_and_swap_from_recorded_values`: pass.
- C1.5 `the_first_reading_has_no_cpu_rate`: pass.
- C1.6 `each_forbidden_edge_is_reported`: pass.
- C1.7 `the_machine_crate_spawns_nothing_and_reads_no_command_line`: pass.
- C1.8 `crate = "sysinfo"` in `deny.toml`: present.
- Red runs (one mutation each, only the named test failed): see the commit body.

## Deviations from plan
- `crates/ralphy-machine/src/parse.rs` — the parent module of `parse/*`: the workspace denies
  `clippy::mod_module_files`, so a folder module needs this file.
- `crates/ralphy-machine/src/sys.rs` — the parent module of `sys/*`, for the same lint; it also holds the
  `NotSupported` fallback for other systems.
- `crates/ralphy-machine/tests/fixtures/linux/meminfo.txt` — on the list as `tests/fixtures/`; listed here
  because the verify script's glob `tests/fixtures/**` (`Path.match`) does not match a file one folder down.
- `crates/ralphy-machine/tests/fixtures/linux/proc_stat_a.txt` — the same cause.
- `crates/ralphy-machine/tests/fixtures/linux/proc_stat_b.txt` — the same cause.
- `crates/ralphy-machine/tests/fixtures/macos/memory.json` — the same cause.
- `crates/ralphy-machine/tests/fixtures/windows/memory.json` — the same cause.
- No `ralphy-proc-util` dependency: the crate calls nothing in it yet, and `cargo machete` fails an unused
  dependency. The dependency rule still allows it.
- `libc` is a `cfg(target_os = "macos")` dependency, not `cfg(unix)`: Linux reads `/proc` with `std` only.
- Two more `windows-sys` features: `Win32_Foundation` (`FILETIME`) and `Win32_System_WindowsProgramming`
  (`SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`, which is not under `Wdk_System_SystemInformation`).

## Decisions
- `parse::macos::memory(stats, page_size, memsize, swap)`: a fourth argument, `hw.memsize`, because
  `vm_statistics64` has no total. Rejected: total as the sum of page counts (it is not the physical memory).
- Used memory as each system's tool shows it: Windows total less available; Linux `MemTotal` less
  `MemAvailable`; macOS app memory (internal less purgeable) + wired + compressed, at most `hw.memsize`.
- Linux busy CPU is all time but idle and iowait; guest time is not added, because user time holds it.
- `Cpu { busy: Option<f64>, cores: Vec<Option<f64>> }`, in percent with two decimals. The first reading has
  `None` for the total and each core; a counter that goes back, or no time between readings, gives `None`.
- A part not in `Parts` is `Err(Unknown::NotSupported)`. Rejected: a fifth `Unknown` variant (the set is
  closed by the plan's Context).
- `Machine` fields are `Known<_>`, so a failed `describe` read is not a 0.
- macOS CPU total is the sum of the per-core ticks of `host_processor_info`; the 32-bit ticks are added in
  `u64`, so a core that wraps gives one `None` total. The host port is asked for once per process
  (`OnceLock`), because each `mach_host_self` adds a reference and libc has no `mach_port_deallocate`.
- Windows memory needs both calls: if `GetPerformanceInfo` fails, the memory reading is `Failed`, not a
  reading without commit. The per-core call reads one processor group (64 processors at most).
- A failed CPU read keeps the previous CPU times, so the next share spans the time since the last good one.

## Surprises / notes
- Cargo warns `unused workspace dependency ralphy-machine` on every command until Stage 2 adds it to
  `ralphy-daemon`. It does not fail any gate row.
- Fixtures: `meminfo.txt` is the live `/proc/meminfo` of the WSL machine. `windows/memory.json` holds this
  machine's values from `Win32_OperatingSystem` (total, available, commit limit and use, as 4 KiB pages).
  `proc_stat_*.txt` and `macos/memory.json` are composed (no Mac here), with numbers shaped like real ones.
- libc 0.2.191 marks `mach_host_self` and `mach_task_self` deprecated (it points to `mach2`); the two sites
  carry `#[expect(deprecated, reason)]`, as `ralphy-proc-util` does for `mach_timebase_info`.
- Manual verification still open: the probe on the operator's Mac and on the Ubuntu 20.04 peer.

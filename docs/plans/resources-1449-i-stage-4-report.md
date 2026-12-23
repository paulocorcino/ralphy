# Stage 4 — GPU on macOS through IOAccelerator — Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `crates/ralphy-machine/src/gpu/macos.rs` — the pure part, compiled on every system: the keys `BUSY`
  (`Device Utilization %`), `BUSY_FALLBACK` (`GPU Activity(%)`), `MEMORY_USED` (`inUseSysMemoryBytes`),
  `MEMORY_USED_APPLE` (`In use system memory`), and `gpu(index, class: Option<String>, statistic: impl
  Fn(&str) -> Option<u64>) -> Gpu`. A missing key is `Err(Unknown::NotSupported)`, never 0; the memory total is
  `NotSupported` (the plan names no key for it). The name is the accelerator's `IOClass`, else `GPU <index>`.
  The native part is an inline `#[cfg(target_os = "macos")] mod native`: `read()` walks the `IOAccelerator`
  services, skips one with no `PerformanceStatistics`, and reads each value through `CFNumber::as_i64` then
  `i64::cast_unsigned`, so a value above `i64::MAX` keeps the unsigned value `IOKit` holds. No accelerator, or a
  registry that cannot be read, is an empty list with no reason (as on Linux).
- `crates/ralphy-machine/src/gpu/macos_tests.rs` (new) — C4.1–C4.3.
- `crates/ralphy-machine/tests/fixtures/gpu/macos/intel-accelerator.json` (new) — the 82 keys of the recorded
  `PerformanceStatistics` (line 61 of the probe output), keys, order and values unchanged. It holds no registry id,
  path, serial or name of the Mac. Values near 2^64 are stored as they are; the test reads them with
  `serde_json` into `u64`, which is exact up to `u64::MAX`.
- `crates/ralphy-machine/tests/probe.rs` — `probe_gpu_on_this_machine` gains a macOS arm: at least one
  accelerator, each with a busy share in 0..=100 and its memory in use. `IGNORED_TESTS` stays 16.
- Consequences: see Deviations.

## Gate results
- Red: C4.1, C4.2 and C4.3 failed against the stub (every value unknown), each on its assertion, not on the
  fixture parse.
- Mutations, each failing only its own test among the 12 `gpu::` tests:
  - `macos.rs` memory read from `MEMORY_USED_APPLE` only fails C4.1;
  - `macos.rs` busy read from `BUSY` only fails C4.2;
  - `macos.rs` `memory_used: Ok(memory_used.unwrap_or(0))` fails C4.3.
- Proofs C4.1–C4.3: 3 passed.
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 46 passed, 1 skipped (the probe); no retry used.
- `cargo clippy -p ralphy-machine --all-targets -D warnings`: Windows, `--target x86_64-apple-darwin`, and Linux
  through `cargo-zigbuild`: all clean.
- The verify script (full `gate --fast` + mac clippy + proofs) runs after the commit; its stamp is the record.

## Acceptance criteria audit
- [x] C4.1 the recorded IntelAccelerator dictionary gives busy 0 % and 134963200 bytes in use.
- [x] C4.2 a dictionary with only `GPU Activity(%)` = 12 gives busy 12.
- [x] C4.3 a dictionary with no memory key gives memory in use unknown, not 0.
- [ ] Manual: the ignored probe on the operator's Mac prints the IntelAccelerator (a person runs it).

## Deviations from plan
- `crates/ralphy-machine/src/gpu.rs` — `#[cfg(target_os = "macos")] mod macos;` became `pub mod macos;` so the pure
  mapping compiles everywhere (as Stages 2 and 3 did); `use macos as native` stays behind the cfg. The busy-share
  rule (a percent, at most 100) moved here as `fn share(u64) -> f64`, one rule for Linux and macOS; the
  `#[cfg(test)] mod tests;` line is gone with the file below.
- `crates/ralphy-machine/src/gpu/linux.rs` — its `share(u32)` now calls `gpu::share`; no behavior change.
- `crates/ralphy-machine/src/gpu/tests.rs` — deleted. Stage 1's seam test read the live machine and expected
  `NotReadYet`; with macOS reading its accelerators it held on no system Ralphy ships on.
- `crates/ralphy-machine/src/sys/iokit.rs` (new) — the `IOKit` helpers of
  the disk reader (`Object` with `next`/`child`/`parent`/`Drop`, `matching`, `property`, `dictionary`, `value`)
  moved here unchanged, plus `text` (a string property), so the GPU reader uses them without a duplicate block
  (jscpd).
- `crates/ralphy-machine/src/sys.rs` — declares `#[cfg(target_os = "macos")] pub(crate) mod iokit;` for the module
  above.
- `crates/ralphy-machine/src/disks/native_macos.rs` — uses `crate::sys::iokit`; its own copies are gone. The BSD
  name is read through `text`; the closure names `text` became `product`. No behavior change.

## Surprises / notes
- No changelog fragment for #1458 exists yet; this stage's file list names none, so a later stage adds it.
- `IOClass` is read as a registry property (the probe output shows it as one); not checked live on a Mac.
- Discrete AMD GPUs on Intel Macs may name their memory `inUseVidMemoryBytes` / `vramUsedBytes`; the plan names
  only the two keys above, so such a GPU shows memory in use as unknown. Noticed, not touched.

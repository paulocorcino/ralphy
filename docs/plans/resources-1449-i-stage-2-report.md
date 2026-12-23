# Stage 2 — GPU on Windows through PDH — Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `crates/ralphy-machine/src/gpu/windows.rs` — the pure part, compiled on every system: `Luid` (high part, then
  low part), `Adapter { luid, name, memory_total, software }`, `Counters { engines, memory }` (the (instance name,
  value) pairs of one PDH collection), `gpus(&Counters, &[Adapter]) -> Vec<Gpu>`, `process_gpu(&[(String, f64)]) ->
  HashMap<u32, f64>`, and the private parsers `engine`, `memory_adapter`, `busiest`, `memory_by_adapter`. The one
  rule "each engine type summed over its instances, then the busiest type, at most 100" is `busiest`, used by the
  adapter share and by `process_gpu`.
- `crates/ralphy-machine/src/gpu/windows_native.rs` (new, `#[cfg(windows)]`) — the native read: one PDH query on
  its own thread (`ralphy-machine-gpu`), opened at the first read and kept; the counters are added with
  `PdhAddEnglishCounterW`; `PdhGetFormattedCounterArrayW` with a retry when instances appear; D3DKMT
  `D3DKMTEnumAdapters2`, then per adapter `KMTQAITYPE_DRIVER_DESCRIPTION` (name), `KMTQAITYPE_GETSEGMENTSIZE`
  (`DedicatedVideoMemorySize`) and `KMTQAITYPE_ADAPTERTYPE` (the `SoftwareDevice` bit), and `D3DKMTCloseAdapter`.
- `crates/ralphy-machine/src/gpu/windows_tests.rs` (new) — C2.1–C2.4.
- `crates/ralphy-machine/tests/fixtures/gpu/windows/engines.tsv`, `memory.tsv` (new) — 819 engine instances and 2
  memory instances, recorded on this machine (see Privacy below).
- `crates/ralphy-machine/tests/probe.rs` — helper `probe_gpu_on_this_machine`, called by the one ignored test:
  prints the time of the first read and a second reading one second later; on Windows it asserts at least one GPU,
  a busy share in 0..=100 and the memory in use. `IGNORED_TESTS` stays 16.
- `crates/ralphy-machine/src/gpu.rs`, `crates/ralphy-machine/src/gpu/tests.rs` — see Deviations.

## Gate results
- Proofs C2.1–C2.4 (`cargo nextest run -p ralphy-machine --locked -E ...`): 4 passed.
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 38 passed, 1 skipped (the probe); no retry used.
- clippy `-D warnings` for `ralphy-machine --all-targets`: Windows exit 0; `x86_64-apple-darwin`
  (`target/mac-clippy`) exit 0; `x86_64-unknown-linux-gnu` through `cargo-zigbuild` exit 0 (the manifest warning
  `unused dependency nvml-wrapper` is Stage 1's, noted there).
- `xtask complexity --check --base main`: pass; the highest new function is below 7 after `serve` was split.
- `xtask oversized --check`: pass (`windows.rs` 170, `windows_native.rs` 361, `windows_tests.rs` 120 lines).
- `typos` on the new files: clean. `cargo fmt`: clean.
- Manual probe (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`): the first read took
  538 ms (time limit 1 s) and gave the NVIDIA adapter with busy `TimedOut`, memory in use and total; one second
  later the same adapter with a busy share. The Basic Render Driver is not listed.
- Full gate and proofs: the verify script, run after the commit (its stamp is the record).

## Acceptance criteria audit
- [x] C2.1 `an_adapter_is_as_busy_as_its_busiest_engine_type`: 3D 40 (pid 10) + 3D 15 (pid 20), Copy 30 → 55.
  red: crates/ralphy-machine/src/gpu/windows.rs `busiest` keeps the last instance (`= *value`) instead of the sum
  fails an_adapter_is_as_busy_as_its_busiest_engine_type
- [x] C2.2 `a_malformed_pdh_instance_is_skipped`: `_Total`, no `luid_`, no `pid_`, a non-numeric pid, and a memory
  instance with no `luid_` are skipped; the good ones are read.
  red: crates/ralphy-machine/src/gpu/windows.rs `engine` reads a bad pid as 0 (`unwrap_or(0)`) fails
  a_malformed_pdh_instance_is_skipped
- [x] C2.3 `a_process_gpu_is_its_busiest_engine`: pid 10 with 3D 40 and Copy 5 → 40.
  red: crates/ralphy-machine/src/gpu/windows.rs `process_gpu` sums every engine of the process (45) fails
  a_process_gpu_is_its_busiest_engine
- [x] C2.4 `recorded_pdh_values_give_each_adapter`: the fixture gives one GPU per LUID with its dedicated memory in
  use; with D3DKMT adapters, the GPU takes the adapter's name and total and the software adapter is left out.
  red: crates/ralphy-machine/src/gpu/windows.rs `gpus` keeps software adapters fails
  recorded_pdh_values_give_each_adapter
- All four failed together against the stub (`gpus` and `process_gpu` returning empty), and each mutation above
  failed only its own test.

## Decisions
- **The PDH query lives on one thread of its own, opened at the first read and kept.** PDH handles are raw pointers
  in `windows-sys`, so `Query` is not `Send`; it is made, used and closed on that thread, and `read()` asks it for a
  collection over a channel. There is no `unsafe impl Send`. If the thread ends, the next read starts a new one.
  Rejected: a query kept in a `static` behind a `Mutex` (needs `unsafe impl Send` on raw handles); a thread-local
  query (the daemon's time-limited read runs each read on a new thread, so a thread-local query would be opened
  each time, 0.5 s).
- **No time limit inside `ralphy-machine` for the GPU.** `gpu::read()` blocks while the first read opens the query.
  The plan puts the time limit in Stage 5 ("read through the time-limited read", C5.2), so the daemon wraps it,
  as it does for disks. Measured first read: 534–538 ms in five runs, once 1.017 s on a cold start (pdh.dll not yet
  in the file cache); that one read would be `TimedOut` in the daemon, and the next read answers.
- **The first read's engine share is `Err(Unknown::TimedOut)`, not 0.** A PDH rate needs two collections. Of the
  four reasons, `TimedOut` is the nearest ("no time has passed for it yet"); the memory in use and the total are
  known on the first read. It happens once per daemon process, since the query is kept.
- **The adapter set is the LUIDs PDH names**; name, total and the software flag come from D3DKMT by LUID. When PDH
  gives nothing at all, each D3DKMT adapter is a GPU with busy and memory in use unknown. A software adapter
  (Microsoft Basic Render Driver, measured: PDH lists it with 0 values) is no GPU, as in Task Manager. An adapter
  PDH names but D3DKMT does not is `GPU <n>` with the total `Failed`. An adapter with no engine instance has busy
  `NotSupported`.
- **The name comes from D3DKMT `KMTQAITYPE_DRIVER_DESCRIPTION`**, in the same `windows-sys` as the total (one
  binding crate, as the plan's door asks). Measured: "NVIDIA GeForce RTX 3060".
- **`gpu::windows` is a `pub` module** (as `disks::windows` is) so its pure functions are compiled and used on every
  system; `process_gpu` is the pure function phase G's `top` can call. `top` is not wired in this stage.

## Deviations from plan
- `crates/ralphy-machine/src/gpu.rs` — `#[cfg(windows)] mod windows;` became `pub mod windows;` so the pure parser
  compiles everywhere (the plan's "compiled everywhere"); `use windows as native` stays behind `cfg(windows)`.
- `crates/ralphy-machine/src/gpu/tests.rs` — `#![cfg(not(windows))]`: Stage 1's seam test reads the live machine,
  and Windows now gives its GPUs. Stages 3 and 4 will meet the same test on Linux and macOS.
- `crates/ralphy-machine/src/gpu/windows_native.rs` — the native read in its own file: in `windows.rs` the file
  reached 516 lines, over the 500-line limit. Pure part and native part are the two responsibilities the plan names.
- Order: the reader was written before the fixture, because the throwaway recorder used the reader's own PDH code
  (`counters()`, made `pub(super)` for that run and set back). The tests were then written from the checks and seen
  red against a stub before the green run.

## Surprises / notes
- **Privacy.** The fixture was recorded by a throwaway test (never committed) with the desktop's own light load
  (3D about 1–3 %, a little video decode); no synthetic GPU load was started, so most values are 0. Replaced: each of
  the 50 PIDs by a made-up PID (1000, 1004, 1008, … in order of first appearance, the same PID everywhere it
  appears), the LUID `0x000126BC` by `0x0000A1B2` and `0x000136BE` by `0x0000C3D4`. Kept: the engine numbers, engine
  types and every value. PDH instance names hold no process or adapter name, and no name is in the fixture.
- D3DKMT on this machine lists three adapters: the NVIDIA card, a DisplayLink USB device (an indirect display
  adapter that reports the NVIDIA card's dedicated memory as its own, and has no PDH instance), and the Basic Render
  Driver. Only the NVIDIA card is a GPU.
- For Stage 5: `gpu::read()` on Windows sets `none_because: None` even when the list is empty (a machine with no
  GPU adapter): `NoGpu` has only `NotReadYet` and this stage did not add a variant. C5.3's "no supported GPU" needs
  either a `NoGpu` variant or the daemon mapping an empty list.
- Noticed, not touched: after a long time with no read (no viewer), the next engine share is the average since the
  last read, as with the CPU reader. Stage 5 reads the GPU only while a viewer holds it, so the first share after a
  pause can span the pause.

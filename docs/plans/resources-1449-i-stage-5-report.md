# Stage 5 â€” The GPU in the machine channel â€” Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `crates/ralphy-daemon/src/machine/gpu.rs` (new) â€” `GpuSample`, `GpuSource`, `GpuReads`, and `GpuReader`: a
  read runs on its own thread and is waited for at most 1 s; while one is blocked the next is `timed_out` at
  once. `insert` writes `gpus` in a frame: a list of `{name, busy, memory_used, memory_total, unknown}`, an empty
  list with the reason word `no_gpu` (`not_supported` for a system not read), or `null` with the reason of the read.
- `crates/ralphy-daemon/src/machine/gpu_tests.rs` (new) â€” C5.1â€“C5.4.
- `crates/ralphy-daemon/src/machine.rs` â€” `mod gpu;`, `MachineMetric::Gpu` (before `Processes`, so a top read of
  the same instant sees a fresh GPU read), `Devices.gpu`, the sample arm.
- `crates/ralphy-daemon/src/machine/views.rs` â€” Summary holds the GPU at 5 s, Performance at 1 s, Top at 5 s;
  `DetailReads.gpu`; summary and Performance frames gain `gpus`. This is the plan's `machine/detail.rs`.
- `crates/ralphy-daemon/src/machine/top.rs` â€” a row gains `gpu` when the GPU read has a process map; `known` is
  `pub(super)` so `gpu.rs` uses it.
- `crates/ralphy-machine/Cargo.toml` â€” the cargo-machete ignore list is deleted; `cargo machete` is clean.

## Gate results
- Narrow proofs C5.1â€“C5.4 pass. `-E 'test(/gpu|detail|machine/)'`: 57 passed, 1 flaky that passed on retry
  (`ralphy-daemon::mux machine_top::the_top_view_reads_the_table_only_while_held`).
- Red, each alone (4 tests):
  - `machine.rs` `hold_forever(MachineMetric::Gpu, ...)` fails `the_gpu_is_not_read_without_a_viewer`
  - `gpu.rs` timeout maps to `Failed` fails `a_blocked_gpu_read_gives_unknown_for_that_read`
  - `gpu.rs` `None => "failed"` fails `no_gpu_sends_an_empty_list_and_a_reason`
  - `top.rs` `shares.get(&0)` fails `only_windows_rows_carry_a_process_gpu`
- `cargo clippy -p ralphy-daemon --all-targets -D warnings`: clean. The verify script runs the full gate.

## Acceptance criteria audit
- [x] C5.1 no read without a viewer (0 reads in 60 s; one read at 5 s once the summary is held; none after it drops)
- [x] C5.2 a blocked source gives `gpus: null`, `unknown.gpus: timed_out`, and `cpu` 37 in the same frame
- [x] C5.3 no GPU gives `gpus: []` and the reason word `no_gpu`
- [x] C5.4 pid 10 carries `gpu: 40` with a process map; with none, the field is absent
- [x] C5.5 no cargo-machete list

## Deviations from plan
- `crates/ralphy-daemon/src/machine/views.rs` is the plan's `machine/detail.rs` (the detail level lives there).
- `crates/ralphy-daemon/src/machine/detail_tests.rs` â€” `Devices` gains `gpu`; the golden test holds one GPU.
- `crates/ralphy-daemon/src/mux/kinds/machine/detail/tests.rs` â€” `Devices` gains `gpu` (call site).
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail.json` â€” regenerated: the frame gains `gpus`. It is
  already read by `ui-tests/shared-replies.test.mjs` as `fixture("machine-detail")`; those UI tests pass.
- The reason word for "no supported GPU" is `no_gpu` (the daemon maps an empty list; no `NoGpu` variant added).

- `crates/ralphy-daemon/src/machine/top.rs` — a Top row gains `gpu` (the stage scope names it), and `known` is
  `pub(super)`; the file list holds no top file because the plan's detail file is split here.

## Surprises / notes
- **Open point, needs a decision:** the per-process GPU (C5.4) works in the daemon, but production gives it no
  data. `gpu::read()` returns only `Gpus`; the engine table that `gpu::windows::process_gpu` needs stays inside
  `windows_native.rs`. So `GpuReader::native()` sends `processes: None` and no Windows row carries `gpu` yet. The
  fix is one additive function in `ralphy-machine` that returns both from one PDH collection (two collections
  close together would give a false rate). It is outside this stage's file list.
- Stage 6 must add `no_gpu` to the `UnknownReason` union and `reasonText` in `wb-machine-store.ts`.
- A peer on an older build sends no `gpus`; the page must treat a missing key as not known.

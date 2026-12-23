# Stage 3 — GPU on Linux: NVIDIA and AMD — Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `crates/ralphy-machine/src/gpu/linux.rs` — the pure part, compiled on every system: `NVML_PATHS` (the four
  absolute system paths, the WSL path last), `NvmlSample { name, busy, memory_used, memory_total }`,
  `nvml_gpu(index, NvmlSample) -> Gpu`, `gpus(&[NvmlSample], sys: &Path) -> Vec<Gpu>` (NVIDIA first, then AMD), and
  the private `amd_gpus` / `amd_gpu` (each `class/drm/card<n>/device` under the root, vendor `0x1002`), `share` (a
  busy percent, at most 100, one rule for NVML and sysfs), `number` and `reason` (sysfs file → value or reason).
  The native part is an inline `#[cfg(target_os = "linux")] mod native`: `read()`, the kept handle `static NVML:
  Mutex<Option<Nvml>>`, `load()` (`Nvml::builder().lib_path(<absolute path>)` over `NVML_PATHS`), `sample`, `of`,
  `unknown` (`NoPermission` → `NotAllowed`, `NotSupported` → `NotSupported`, else `Failed`).
- `crates/ralphy-machine/src/gpu/linux_tests.rs` (new) — C3.1–C3.5.
- `crates/ralphy-machine/tests/fixtures/gpu/linux/` (new) — three hand-made sysfs trees: `amd` (card1, vendor
  `0x1002`, busy 37, VRAM 1024 of 8192 MiB, and a connector folder `card1-DP-1` that is not a card), `intel`
  (card0, vendor `0x8086` only), `unreadable-busy` (an AMD card with `gpu_busy_percent` = `abc`). No data from
  this machine.
- `crates/ralphy-machine/tests/probe.rs` — `probe_gpu_on_this_machine` gains a Linux arm: each GPU has its memory
  total and its memory in use, used ≤ total (a Linux machine may have no GPU, so no count is asserted).
  `IGNORED_TESTS` stays 16.
- `crates/ralphy-machine/src/gpu.rs`, `crates/ralphy-machine/src/gpu/tests.rs` — see Deviations.

## Gate results
- Red: C3.1, C3.2, C3.3 and C3.5 failed against the stub (empty list, empty path list, index as name); C3.4 passed
  against the stub (a negative check) and was seen red by its mutation below.
- Proofs C3.1–C3.5: 5 passed.
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 43 passed, 1 skipped (the probe); no retry used.
- clippy `-D warnings`, `ralphy-machine --all-targets`: Windows exit 0; `x86_64-unknown-linux-gnu` through
  `cargo-zigbuild` (`target/linux-clippy`) exit 0; `x86_64-apple-darwin` (`target/mac-clippy`) exit 0.
- `cargo machete`: clean (nvml-wrapper is now used and still on the ignore list until Stage 5).
- `xtask complexity --check --base main`: pass; no function of `gpu/linux.rs` at 7 or more.
- `xtask oversized --check`: pass (`linux.rs` 207 lines, `linux_tests.rs` 76). `typos`, `cargo fmt --check`: clean.
- Manual probe in WSL (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`, scratch target dir
  under WSL `/tmp`, deleted after; the WSL peer daemon was not touched): passed. NVML loaded from
  `/usr/lib/wsl/lib/libnvidia-ml.so.1`; the first read took 160 ms (load, init and one sample) and gave the NVIDIA
  card's name, busy share, memory in use and total; the second read gave the same card.
- Full gate and proofs: the verify script, run after the commit (its stamp is the record).

## Acceptance criteria audit
- [x] C3.1 `nvml_loads_from_absolute_system_paths_only`: every path starts with `/` and has no `..`; the list holds
  `/usr/lib/wsl/lib/libnvidia-ml.so.1`. (`Path::is_absolute` is false for `/usr/...` on Windows, so the test
  checks the leading `/`.)
  red: crates/ralphy-machine/src/gpu/linux.rs the WSL path replaced by the bare name `libnvidia-ml.so.1` fails
  nvml_loads_from_absolute_system_paths_only
- [x] C3.2 `an_nvml_sample_gives_busy_and_memory`: busy 22, 2441 of 12288 MiB → busy 22.0 and those bytes.
  red: crates/ralphy-machine/src/gpu/linux.rs `nvml_gpu` takes `memory_used` from `memory_total` fails
  an_nvml_sample_gives_busy_and_memory
- [x] C3.3 `amd_sysfs_gives_busy_and_vram`: the `amd` tree gives one GPU, busy 37, 1024 of 8192 MiB.
  red: crates/ralphy-machine/src/gpu/linux.rs `amd_gpu` reads `memory_used` from `mem_info_vram_total` fails
  amd_sysfs_gives_busy_and_vram
- [x] C3.4 `an_intel_card_alone_gives_no_gpu`: the `intel` tree with no NVML sample gives an empty list.
  red: crates/ralphy-machine/src/gpu/linux.rs `amd_gpu` accepts any non-empty vendor fails
  an_intel_card_alone_gives_no_gpu
- [x] C3.5 `an_unreadable_busy_value_is_unknown`: `abc` gives busy `Err(Failed)`, not 0.
  red: crates/ralphy-machine/src/gpu/linux.rs `amd_gpu` busy `.or(Ok(0))` fails an_unreadable_busy_value_is_unknown
- Each mutation was applied alone and failed only its own test of the five (scripted run, file restored after).

## Decisions
- **The NVML handle is kept in `static NVML: Mutex<Option<Nvml>>`.** Its start costs about 46 ms (research) and
  the daemon reads the GPU each 1 s or 5 s. `Nvml` is `Send + Sync` and NVML is thread-safe, so a plain static
  works and needs no thread of its own (unlike the PDH query of Stage 2, whose raw handles are not `Send`). The lock
  keeps one load at a time. When no path loads, or `device_count` fails, the handle is `None` and the next read
  loads again (the plan's Swept: "a failed NVML init is tried again at the next read"). The static is never
  dropped, so `nvmlShutdown` does not run; the process end frees it. Rejected: a thread-local handle (the daemon's
  time-limited read uses a new thread per read, so it would start NVML each time).
- **A load or init failure is `None`, not an error** (`.init().ok()` in `load`): D5 says no driver is no NVIDIA
  item, never an error, and `Gpus` has no field for it. `none_because` stays `None` on Linux, as on Windows
  (Stage 2); C5.3's reason "no supported GPU" is Stage 5's.
- **The AMD name is `AMD GPU (card<n>)`.** sysfs has `product_name` only on some boards; the card name keeps two
  AMD cards apart. A card whose `vendor` file cannot be read is not AMD. A folder of `class/drm` whose name is not
  `card` + digits (a connector such as `card1-DP-1`, `renderD128`) is skipped. Cards are in the order of their number.
- **sysfs file reasons:** missing → `NotSupported`, permission → `NotAllowed`, other I/O or a value that does not
  parse → `Failed`. The rule is the same as `sys/linux.rs::reason`, but that module is Linux-only and this reader is
  compiled everywhere, so it has its own copy (`reason`).

## Deviations from plan
- `crates/ralphy-machine/src/gpu.rs` — `#[cfg(target_os = "linux")] mod linux;` became `pub mod linux;` so the pure
  reader compiles everywhere and the Windows suite runs it on the fixtures (as Stage 2 did for `windows`);
  `use linux as native` stays behind `cfg(target_os = "linux")`.
- `crates/ralphy-machine/src/gpu/tests.rs` — `#![cfg(not(any(windows, target_os = "linux")))]`: Stage 1's seam test
  reads the live machine, and Linux now gives its GPUs (an empty list with no reason on a machine with no NVIDIA or
  AMD GPU). It now runs on macOS only, until Stage 4.
- The fixture files below are inside the planned folder `crates/ralphy-machine/tests/fixtures/gpu/linux/`, but
  the verify script's glob `.../linux/**` goes through `Path.match`, where `**` matches one segment on Python 3.11,
  so the nested sysfs trees do not match it. Listed here so the scope check reads them:
- `crates/ralphy-machine/tests/fixtures/gpu/linux/amd/class/drm/card1-DP-1/status`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/amd/class/drm/card1/device/gpu_busy_percent`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/amd/class/drm/card1/device/mem_info_vram_total`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/amd/class/drm/card1/device/mem_info_vram_used`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/amd/class/drm/card1/device/vendor`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/intel/class/drm/card0/device/vendor`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/unreadable-busy/class/drm/card0/device/gpu_busy_percent`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/unreadable-busy/class/drm/card0/device/mem_info_vram_total`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/unreadable-busy/class/drm/card0/device/mem_info_vram_used`
- `crates/ralphy-machine/tests/fixtures/gpu/linux/unreadable-busy/class/drm/card0/device/vendor`
- The native NVML part is an inline `mod native` in `linux.rs`, not a separate file: the file list names
  `linux.rs` for it, and the file stays at 207 lines.

## Surprises / notes
- `nvml-wrapper`'s own default load (`Nvml::init()`) uses the bare name `libnvidia-ml.so.1`; Ralphy never calls it.
- For Stage 5: `gpu::read()` on Linux blocks for the NVML load and start on the first read (160 ms measured in
  WSL), and for each read while no path loads (four failed `dlopen` calls, cheap).
- Inside WSL, `/sys/class/drm` has no AMD card, so only NVML gives the GPU there.
- Noticed, not touched: `crates/ralphy-machine/src/sys/linux.rs` `reason` and the new `gpu/linux.rs` `reason` are
  one rule in two places; merging them needs a module compiled everywhere for it (a design choice outside this
  stage's files).

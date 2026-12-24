# Stage 1 — Spike: the GPU crates pass cargo deny, and the GPU seam — Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `crates/ralphy-machine/Cargo.toml` — `nvml-wrapper = "0.13"` under `cfg(target_os = "linux")`; `windows-sys`
  features `Wdk_Graphics_Direct3D` and `Win32_System_Performance`; `[package.metadata.cargo-machete] ignored =
  ["nvml-wrapper"]` (Stage 5 deletes it). `objc2-io-kit` 0.3 and `objc2-core-foundation` 0.3 were already macOS
  dependencies (phase C), so only `nvml-wrapper` needs the ignore entry.
- `Cargo.lock` — 9 new packages: `nvml-wrapper` 0.13.0, `nvml-wrapper-sys` 0.10.0, `libloading` 0.8.9,
  `wrapcenum-derive` 0.4.1, `darling`/`darling_core`/`darling_macro` 0.20.11, `fnv` 1.0.7, `ident_case` 1.0.1.
  None is a second version of a crate already in the lock. `thiserror` 1.0.69 and `bitflags` 2 were already there.
- `crates/ralphy-machine/src/gpu.rs` (new) — `Gpu { name, busy: Known<f64>, memory_used: Known<u64>,
  memory_total: Known<u64> }`, `NoGpu::NotReadYet`, `Gpus { gpus, none_because }` with `Gpus::none(reason)`,
  `pub fn read() -> Gpus` dispatching to `windows`/`linux`/`macos` by `cfg`, and an inline fallback `native` for
  other systems.
- `crates/ralphy-machine/src/gpu/windows.rs`, `linux.rs`, `macos.rs` (new) — stubs: `Gpus::none(NoGpu::NotReadYet)`.
- `crates/ralphy-machine/src/gpu/tests.rs` (new) — C1.4 `the_gpu_seam_gives_no_gpu_yet`.
- `crates/ralphy-machine/src/lib.rs` — `pub mod gpu;`.

## Gate results
- `cargo deny --all-features check bans`: `bans ok`. `check licenses`: `licenses ok`.
- `cargo tree --locked -i objc2 --target x86_64-apple-darwin`: one `objc2` v0.6.5 (not ambiguous).
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 35 passed, 1 skipped (the P11 probe).
- clippy `-D warnings` for `ralphy-machine`: Windows, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu` all exit 0.
- `cargo machete`: no unused dependency. `cargo fmt --check`: clean.
- Full gate and proofs: the verify script, run after the commit (its stamp is the record).

## Acceptance criteria audit
- [x] C1.1 cargo deny bans passes with the GPU crates.
- [x] C1.2 cargo deny licenses passes with the GPU crates.
- [x] C1.3 one `objc2` version in `Cargo.lock`.
- [x] C1.4 `gpu::read()` gives an empty list and `NoGpu::NotReadYet` ("not read on this system yet").
  red: crates/ralphy-machine/src/gpu/windows.rs the stub returns `none_because: None` fails
  the_gpu_seam_gives_no_gpu_yet (only that test failed, 34 passed).

## Decisions
- The reason for an empty list is its own enum `NoGpu` (one variant `NotReadYet` now), not a new `Unknown` variant.
  Rejected: `Unknown::NotSupported` — its rule is "this system does not have it", which would say a machine has no
  GPU when Ralphy only does not read it; and a new `Unknown` variant — every exhaustive match on `Unknown` in the
  daemon would change in a stage that does not own it. The daemon maps `NoGpu` to text in Stage 5.
- `Gpus { gpus: Vec<Gpu>, none_because: Option<NoGpu> }` instead of `Result<Vec<Gpu>, NoGpu>`: the check asks for an
  empty list *and* a reason; Stages 2–4 may set `none_because` only when the list is empty.

## Deviations from plan
- None in files. `objc2-io-kit` and `objc2-core-foundation` were already macOS dependencies, so Stage 1 did not add
  them and the machete ignore list holds only `nvml-wrapper`.

## Surprises / notes
- cargo 1.100 prints a manifest warning `unused dependency nvml-wrapper` (`cargo::unused_dependencies`, warn by
  default) for the Linux target until Stage 3 uses the crate. Exit code stays 0; `-D warnings` after `--` does not
  cover cargo's manifest lints.
- `nvml-wrapper` uses `thiserror` 1.0.69, which `deny.toml` already skips with the reason "filedescriptor of
  portable-pty". The skip now has a second user; when portable-pty moves to thiserror 2 the skip stays needed until
  `nvml-wrapper` moves too. The skip's reason text may need an update then (not touched: `deny.toml` is not this
  stage's file).

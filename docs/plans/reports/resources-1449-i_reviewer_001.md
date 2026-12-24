verdict: pass-with-fixes

# Reviewer gate: resources-1449-i (deep)

Reviewed range `e80eed573..e758747c0`. One fresh Opus reviewer, one fix round (`721404820`,
`b8cb3a7e2`, `ab92ec01d`), the parent's F4 (`8a…` see below), one re-review (the gate's tier is
critical), and one parent fix for the re-review's finding (`fb494df31`).

## Reviewer verdict

fail: the final gate was red, and the plan's per-process GPU had no production source.
- **Checks:** all 26 checks, C1.1–C6.4, had a located assertion. C1.4 was retired by a parent
  ruling (`e758747c0`) to `test(/^gpu::/)`, because Stage 4 deleted the stub test on purpose.
  The reviewer accepted the ruling and noted that C1.4 now repeats C2–C4.
- **Fault table:** no mutant survived.

| # | Fault | Proof | Result |
|---|---|---|---|
| 1 | Windows `busiest` sums instead of taking the busiest type | `test(/^gpu::/)` | killed (C2.1, C2.3) |
| 2 | Linux vendor filter flipped | same | killed (C3.4) |
| 3 | `gpu::share` capped at 10 | same | killed (C3.2, C3.3, C4.2, C4.3) |
| 4 | summary GPU hold 1 s instead of 5 s | C5.1 | killed |
| 5 | a missing `gpus` key read as `no_gpu` | C6.3 | killed |

- **Lens, clean:**
  - Every PDH and D3DKMT site has its `// SAFETY:` line, and the query lives on one thread.
  - NVML loads only from absolute paths.
  - Moving the IOKit helpers did not change disk behaviour.
  - The ADE uses `x-text` only.
  - The fixtures hold no data of the machine.
  - P11: one ignored test.

## Arbiter classification

| ID | `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|---|
| F1 | `daemon/src/machine/views.rs:69`, `machine.rs:163` | high | must-fix | yes | yes | the GPU read blocked the sampler; `machine_top` missed 6 s |
| F2 | `daemon/src/machine/gpu.rs:66`, `gpu/windows_native.rs:33` | high | must-fix | yes | yes | the plan's per-process GPU had no production source |
| F3 | `tests/mux/peer_channel.rs:193` | info | nice-to-have | no | - | load flake; this phase's code does not run there |
| F4 | `assets/ui/wb-machine-reason.ts:30` | low | must-fix | yes | yes | "GPU not found" on a machine whose GPU is skipped on purpose |
| F5 | `gpu/windows_native.rs:268` | low | nice-to-have | no | no | D3DKMT adapters enumerated on each read |
| F6 | C1.4 ruling | note | nice-to-have | no | - | accepted; `gpu::read()` dispatch only proven by the probe |
| F7 | `gpu/windows_native.rs:58` | low | nice-to-have | yes | no | no recovery if the PDH thread hangs (design choice) |
| F8 | `resources-1449-i-stage-5-report.md` | low | must-fix | no | yes | double-encoded dashes |
| R1 | `daemon/src/machine/gpu.rs:99` | medium | must-fix (parent) | yes | yes | re-review: a sample from before the views closed showed as live |
| R2 | `daemon/src/machine.rs:98` | low | must-fix (parent) | no | yes | comment said the Top share is fresh; it is one tick old |
| R3 | `gpu/windows_native.rs` | low | nice-to-have | yes | no | the first rate after a long gap averages the whole gap |

## Fixes applied

- **F1, `721404820`:** `GpuReader::read()` returns at once.
  - It gives back the sample finished since the last tick, and starts the next read on its own thread when none runs.
  - A late sample is kept. Before the first sample the views say `first_reading`, a read past 1 s gives `timed_out`, and a thread that does not start gives `failed`.
  - `machine_top` passed 5/5 under stress, and 5/5 alone.
- **F2, `b8cb3a7e2`:** `ralphy_machine::gpu::Sample { gpus, processes }` and `read_sample()`. On Windows both come from one PDH collection, through the pure `windows::sample`.
  - red: `windows.rs processes: None in sample`.
- **F4, `93cc68b59` (parent):** the fixer stopped here. "No supported GPU" fails the label rule, because "GPU" is not in the list of proper nouns. The parent used "GPU not supported", which keeps GPU first.
- **F8, `ab92ec01d`:** 11 lines repaired.
- **R1 and R2, `fb494df31` (parent):**
  - A sample carries when its read started, and is dropped when that is longer ago than the longest hold (5 s) plus the limit.
  - The C5.2 test also checks the CPU of the timed-out frame.
  - The comment states the one-tick lag.
  - red: `gpu.rs read keeps a sample of any age`.

`gate --fast` is green at `fb494df31`.

## Resolved by the parent

- **F3:** the test holds no machine detail view, so no GPU read runs in it. It is the known load-flaky class, and it passes alone.
- **F5, F7, R3:** performance and recovery choices that need a design decision in the PDH thread. They stay open for a person.

## Pending

None. Open notes for the program summary: F5, F6, F7 and R3, the Stage 6 manual browser check,
and the probes on the Mac, in WSL and on Linux.

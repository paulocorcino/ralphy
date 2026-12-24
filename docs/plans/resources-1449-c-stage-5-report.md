# Stage 5 — The idle cost measured and the changelog — Post-stage report

**Backlog items:** #1452 (budget, changelog)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-c.md

## Files changed

- `crates/ralphy-machine/tests/probe.rs` - the existing ignored probe (`a_live_reading_has_cpu_and_memory`,
  not a new test) times 1,000 `Reader::read(cpu + memory)` calls after its own checks, and prints the mean
  and the share of one core at one read per 5 s. No second ignored test.
- `docs/research/host-resources-0107/windows.md` - under section 4 (CPU), the line
  `Measured idle cost (2026-12-22, build 26300): 0.0022 % of one core` with its method in one sentence.
- `docs/ARCHITECTURE.md` - the owner row of the machine load (line ~143) now reads "CPU and memory (built)"
  and keeps "disks, network, GPU, processes and listening ports (planned)"; the fact row (line ~261) reads
  "(built, ADR-0107 D2, D6, D7)" in place of "(planned, ...)".
- `changelog.d/1452.md` - (new) `kind: feature`, headline "Machine meter", topic `machine-load`.
- `docs/plans/resources-1449-c-stage-5-report.md` - (new) this report.

## Measurement

- Run: `cargo test -p ralphy-machine --release --test probe -- --ignored --nocapture` on Windows 11 Pro
  10.0.26300, exit 0.
- Output: mean read of cpu and memory over 1,000 calls: 109.356 µs; share of one core at one read per
  5 s: 0.0022 %.

## Gate results

- `cargo nextest run -p ralphy-machine --locked --retries 2`: 7 passed, 1 skipped (the ignored probe),
  no retry needed.
- `cargo fmt -p ralphy-machine -- --check`: pass.
- `cargo run -q -p xtask -- changelog --check`: pass (exit 0).
- `gate --fast` and the Windows workspace suite: run by the verify script after the commit.

## Acceptance criteria audit

- C5.1 `windows.md` records the measured idle cost under 0.01 % of one core: pass (0.0022 %).
- C5.2 the changelog fragment of #1452 is a `feature`: pass (`kind: feature`).

## Deviations from plan

- `docs/ARCHITECTURE.md`: the brief names "the two rows" without the line numbers. The two rows that carry
  the machine load are the owner row (line ~143) and the fact row (line ~261). The owner row also covers
  disks, network, GPU, processes and ports, which are still planned, so it is split: CPU and memory
  "(built)", the rest "(planned)". Rows of the memory state (ADR-0107 D9, D12) stay planned: the memory
  state is not built in `ralphy-daemon/src`.

## Surprises / notes

- The C5.1 regex `0\.00\d+ % of one core` accepts only values from 0.0000 to 0.0099 %. The measured
  0.0022 % passes, but a machine with a read near 0.5 ms (0.01 %) would fail the proof, not the cost.

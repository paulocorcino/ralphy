# Stage 1 — The sampler leaves the registry and holds one interval per metric — Post-stage report

**Backlog items:** #1450
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-a.md

## Files changed
- `crates/ralphy-daemon/src/sampler.rs` (new): `Sampler<M>`, `Hold<M>`, `SampleFn<M>`; `hold`,
  `hold_forever`, `#[cfg(test)] held`. One task per instance (`run`), started by the first hold and
  aborted when the last hold drops; a `tokio::sync::Notify` wakes it when the holds change. Each held
  metric keeps an anchor instant; it is due at `anchor + smallest held interval`, and the metrics due
  at one instant go to the sample function in one call, on `spawn_blocking`.
- `crates/ralphy-daemon/src/sampler/tests.rs` (new): C1.1–C1.5 under paused tokio time, with a
  sample function that records the second and the due set of each call.
- `crates/ralphy-daemon/src/lib.rs`: `mod sampler;`.
- `crates/ralphy-daemon/src/process_registry/observers.rs`: the adapter. A private
  `enum RegistryMetric { Totals, PerProcess }`; `Observers` wraps a `Sampler<RegistryMetric>`;
  `acquire` takes one hold per metric the observer names; `ObserverGuard` keeps the holds; the
  due set becomes a `Metrics` value (`Metrics::of`). `Metrics`, `Observer`, `SampleFn`,
  `Observers::new`, `Observers::acquire` and `#[cfg(test)] running()` keep their signatures.
  `running()` returns the smallest held interval and the metrics held.
- `crates/ralphy-daemon/src/process_registry/tests.rs`: `the_sampler_runs_at_the_smallest_interval`
  is replaced by `each_registry_metric_runs_at_its_own_interval`; the `Fake` counts its `facts` reads.
- `changelog.d/1450.md` (new): `kind: internal`.
- `crates/ralphy-daemon/src/process_registry.rs`: not changed. `observe` still builds
  `Observers::new(...)`, which now builds the registry's `Sampler<RegistryMetric>` inside.

## Gate results
- Named proofs C1.1–C1.8: pass.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2146 passed, 0 flaky.
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: pass.
- `cargo fmt --all --check`, `oversized --check`, `complexity --check --base main`
  (`take_due` 9, `run` 7), `changelog --check`: pass.
- `gate --fast`: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C1.1 `no_hold_reads_nothing`
- [x] C1.2 `each_metric_runs_at_its_own_interval`
- [x] C1.3 `a_metric_runs_at_its_smallest_held_interval`
- [x] C1.4 `a_permanent_hold_runs_with_no_reader`
- [x] C1.5 `the_last_dropped_hold_stops_the_reads`
- [x] C1.6 `each_registry_metric_runs_at_its_own_interval`
- [x] C1.7 `the_survey_holds_an_observer_while_on` (unchanged)
- [x] C1.8 `the_first_observer_starts_sampling_and_the_last_stops_it` (unchanged)

## Deviations from plan
- `process_registry.rs` is not changed: `Observers::new` builds the sampler, so `observe` keeps its
  body. No file outside the list is touched.

## Decisions
- The first read of a metric comes one interval after its first hold, not at once. C1.2 fixes this
  (B at 10 s read at 10 s and 20 s, twice in 20 s). Rejected: a read at once, as the old
  `tokio::time::interval` did: C1.2's counts and the shared call at 10 s cannot hold with it. The
  survey's first totals read now comes at 60 s instead of 0 s; its lines keep the 60 s rhythm.
- A metric's next instant is its anchor plus its smallest held interval, so a hold at a smaller
  interval takes effect at once (a metric already late is read on the next wake), and dropping the
  fast hold moves the next read to `anchor + slower interval` (C1.3: 10 s, then 20 s and 30 s).
  A missed interval moves the anchor to now (the old `MissedTickBehavior::Skip`).
- `hold_forever` has no caller outside the tests until phase C, so it carries
  `#[cfg_attr(not(test), expect(dead_code, reason = ...))]`. Phase C deletes the attribute.

## Surprises / notes
- C1.5's mutation (release keeps the last hold) also fails the two unchanged registry tests
  (`the_first_observer_starts_sampling_and_the_last_stops_it`, `the_survey_holds_an_observer_while_on`):
  stopping at the last drop is one rule that the adapter tests also see. The plan keeps those two
  tests unchanged, so C1.5 was not given a narrower mutation.
- `Registry::register` runs a resync, which reads `facts` once; C1.6 counts the reads after the
  observers are added.
- `tokio::time::Instant::now()` reads the paused clock from a `spawn_blocking` thread, so the
  sampler tests record exact seconds.

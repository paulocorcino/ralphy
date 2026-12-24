# Stage 2 — Two attention kinds, their warnings and their Telegram text — Post-stage report

**Backlog items:** #1454
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-e.md

## Files changed
- `crates/ralphy-daemon/src/machine/warnings.rs` (new) — `WARNINGS` (a `LazyLock<Warnings>`),
  `Warnings::new(name)`, `memory(at_ms, Option<MemoryInputs>)` (the 30 s rule: `short_from` is the
  first reading of an unbroken run of "short"; the request ends at the first "normal"; while open
  its detail follows `short_of`), `disks(at_ms, &Volumes)` (opens under 5 % **and** under 5 GB,
  ends above 10 % **or** above 10 GB; a mount gone from the list ends its request, an unreadable
  one keeps it and is logged once), `disks_unread(why)` (a failed list is logged once until a
  list is read again), `requests()` (memory first, then disks by mount). `GB` is 10^9. The detail
  of a disk is `<mount> has <x.y> GB free (<n> %)`. `since` is the time of the reading that opened
  the request. The name is read when a request opens: `crate::vault::host_name` (the daemon
  identity's name); under `cfg(test)` the static's name is `box`, so a unit test never reads the
  operator's store.
- `crates/ralphy-daemon/src/machine/warnings/tests.rs` (new) — C2.1–C2.4, C2.9, C2.10.
- `crates/ralphy-daemon/src/machine.rs` — `MachineMetric::Volumes`, held forever at 60 s
  (`CHECK_DISKS_EVERY`) beside `Load` at 5 s; `Sources { read, disks }` and `Sources::sample`;
  `DisksFn`; `Machine::start(read, disks, warnings: &'static Warnings)`; `start_native` passes
  `ralphy_machine::volumes::local` and `&WARNINGS`; each 5 s reading feeds
  `warnings.memory(at_ms, MemoryInputs::read(memory))`.
- `crates/ralphy-daemon/src/attention.rs` — `Kind::MemoryShort`, `Kind::DiskNearlyFull`, not
  dismissable; `list` chains `crate::machine::WARNINGS.requests()` last; the id list of the
  `AttentionRequest` doc comment.
- `crates/ralphy-daemon/src/attention/telegram.rs` — `what()`: `is short of memory`,
  `has a nearly full disk`; `subject_of()`: `The machine "<name>"`.
- `crates/ralphy-daemon/src/attention/telegram/tests.rs` — C2.6 (memory and disk text).
- `crates/ralphy-daemon/src/attention/telegram/peer_tests.rs` — C2.7 with `fake_peer`.
- `crates/ralphy-daemon/src/attention/tests.rs` — C2.8.
- `crates/ralphy-daemon/src/routes/api_attention/tests.rs` — C2.5.
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--memory-short.json` (new),
  `crates/ralphy-daemon/ui-tests/fixtures/api-attention--disk-nearly-full.json` (new) — written
  with `UPDATE_GOLDEN=1`; no volatile field (the fake clock fixes `since`).
- `changelog.d/1454.md` (new) — `kind: feature`, `topic: machine-load`.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` — (second commit, parent ruling) the
  test `api-attention machine requests: each kind keeps its id and cannot be dismissed` reads
  `fixture("api-attention--memory-short")` and `fixture("api-attention--disk-nearly-full")` and
  asserts each kind, its id (`machine-memory`, `machine-disk:…`) and `dismissable: false`.

## Gate results
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2164 passed (5 leaky), 2 skipped; no
  test passed only on a retry.
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings` (Windows): pass.
- `cargo fmt -p ralphy-daemon -- --check`: pass. `typos` on the changed paths: pass.
- `xtask complexity --check --base main`: pass; `subject_of` reached 7 with the new branch, so the
  machine subject is its own function (`machine_subject`), and the unreadable-mount log of
  `Warnings::disks` is `Inner::log_unreadable`; no function of this stage is at 7 or more now.
- `xtask changelog --check`: pass.
- Largest changed file: `peer_tests.rs`, 438 lines; no line over 100 characters.
- The verify script (gate --fast, proofs) runs after the commit; its stamp is the record.

## Acceptance criteria audit
- [x] C2.1 `memory_short_for_thirty_seconds_opens_a_request` — also: a normal reading inside the
  30 s starts the count again.
- [x] C2.2 `the_memory_request_ends_only_when_the_level_is_normal`
- [x] C2.3 `a_disk_opens_a_request_under_five_percent_and_five_gb`
- [x] C2.4 `a_disk_request_ends_above_ten_percent_or_ten_gb` — same id and `since` while open.
- [x] C2.5 `dismissing_a_machine_request_is_refused` — with a Linux-style mount (`/no-such-disk`).
- [x] C2.6 `a_machine_request_sends_the_machine_and_the_resource` — memory and disk text.
- [x] C2.7 `a_peer_memory_request_is_sent_with_the_peer_machine_name`
- [x] C2.8 `a_peer_machine_request_reaches_the_main_list`
- [x] C2.9 `the_attention_reply_of_a_machine_request_keeps_its_fields` — both golden replies.
- [x] C2.10 `the_disk_check_runs_every_minute_with_no_reader` — none at 59.5 s, one at 60.5 s,
  two at 120.5 s; the check feeds the warning.
- Each new test was seen red alone: each of the ten mutations in the commit body failed exactly
  its one new test and none of the other nine.

## Deviations from plan
- `crates/ralphy-daemon/src/machine/tests.rs` — consequence: `Machine::start` takes the disks
  source and the warnings, so its two callers there pass `no_disks()` and a leaked `Warnings`.
- The disk id percent-encodes `%` and `/` of the mount (`machine-disk:%2F` for `/`); see
  Decisions.
- The machine name has no host-name fallback; see Decisions.

## Decisions
- **Parent ruling (2026-12-22, relaunch).** The first commit stopped on the `ratchets` row of
  `gate --fast`: `shared_replies::message_types_without_a_shared_reply_match_the_baseline` found
  no `ui-tests/*.test.mjs` that reads the two new fixtures. The parent added
  `shared-replies.test.mjs` to the file list: one test reads both fixtures and asserts kind, id
  and `dismissable: false`. It lands in a second commit with the same subject; the first commit
  is kept. The parent also accepted the two decisions below as they are.
- **A `/` of a mount is `%2F` in the id.** Shape: `machine-disk:<mount>` with `%` → `%25` and
  `/` → `%2F` (`C:` stays `machine-disk:C:`, `/home` is `machine-disk:%2Fhome`). Rejected: the
  raw mount — every reader of an id (`peer_of` of the dismiss route, `sends_runs_of`, the page)
  reads the text before the first `/` as a peer's daemon id, so dismissing `machine-disk:/`
  answered 502 (seen in C2.5) instead of 409. The door's prefix and kind are kept; only the
  encoding of the mount is added.
- **The machine's name is the daemon identity's name, read when a request opens**
  (`crate::vault::host_name`, the rule the cloud copies already use; `host` with no identity).
  Rejected: a host-name fallback through the `hostname` crate — a new dependency edge of
  `ralphy-daemon` for a daemon with no identity, which is a daemon still in its first-run setup.

## Surprises / notes
- The ratchet matches the literal text `fixture("<name>")`, so a test that builds the name in a
  loop is not seen; the new test calls `fixture(...)` with each literal name.
- Second commit: the new UI test was seen red twice on fixture copies (`dismissable: true` in
  the disk fixture; kind `memory-low` in the memory fixture), then restored. The UI suite: 2185
  pass, 0 fail. `cargo nextest run -p xtask -E 'test(shared_replies)'`: 2 passed.
- Stage 3: a disk request's id holds the encoded mount; the mount to show is in `detail`. A
  peer's machine request has `id` `<daemon_id>/machine-…` and no `console` or `repo`.
- Every `router()` starts a `Machine` (phase C), and all of them feed the one `WARNINGS`; in
  production there is one router.

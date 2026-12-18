# Stage 6 — The daemon starts each Always on console by itself — Post-stage report

**Backlog items:** #755, ADR-0083 D10, D13
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed

- `crates/ralphy-daemon/src/routes/ws_session/always_on.rs` (new): `starts(desk, live, me)`
  (pure: the local Always on records with no live session; a record with no `daemonId` is
  local); `query_for(record)` builds the same launch request the page's `relaunchRequest` sends;
  `StartPass::run` loads the desk off the runtime and launches each record through
  `Open::decide` with a `Background` start, dropping the attachment; a refused launch (repo
  gone) logs one `warn` line and the pass goes on; `spawn_start_always_on(shared)` spawns
  the pass once per router. The four tests are inline.
- `crates/ralphy-daemon/src/routes/ws_session.rs`: `mod always_on;`, re-export of
  `spawn_start_always_on`; `SessionQuery.background` (`#[serde(skip)]`, so a page can never
  set it) and `SessionQuery::start_priority()`.
- `agent_launch.rs`, `console_launch.rs`, `peer_console.rs`: `admit(...)` reads
  `query.start_priority()` instead of the fixed `Clicked`. The launch of one record was
  already a channel-free function (`Open::new(..).decide()` returns an `Opened` value); now
  a caller with no channel can ask for a background start.
- `crates/ralphy-daemon/src/routes.rs`: `spawn_start_always_on(&shared)` in `build_router`.

## Gate results

Local, before the commit: `cargo fmt --all --check` ok; clippy `-p ralphy-daemon
--all-targets --all-features -D warnings` ok; nextest (always_on, ws_session,
peer_session_query) 55 passed; jscpd 0 new clones.

## Acceptance criteria audit

- C6.1 `the_start_pass_picks_local_always_on_records` — pass; red when `is_local` is dropped.
- C6.2 `the_start_pass_starts_each_record_once` — pass; red when both the live filter in
  `starts` and the record join in `console_launch.rs` are removed (either one alone keeps a
  single start: two guards).
- C6.3 `an_always_on_console_runs_with_no_page` — pass; red when the spawn in `routes.rs`
  is removed.
- C6.4 `a_record_whose_repo_is_gone_is_skipped` — pass; red when a refusal stops the pass.

## Deviations from plan

- `starts` takes a third argument, `me` (this daemon's id), because "local" is decided by the
  record's `daemonId`.
- The priority rides on `SessionQuery` (a skipped serde field) and not on `Open`, so
  `upgrade.rs` (outside the file list) is untouched.
- `crates/ralphy-daemon/src/tests/peer_session_query.rs` (outside the list, mechanical): its
  full `SessionQuery` literal gets `background: false`. The verify script's file check will
  name this file.
- "Not in a test router that builds no store": the pass is not spawned when `desk.toml` has
  no parent folder (the relative `does-not-exist` registry of many tests) or no tokio runtime.

## Surprises / notes

- A record of a peer (`daemonId` of another daemon) is not started: a WSL free console that
  runs through `wsl.exe` on this machine is therefore not an Always on start yet.
- Log lines name the record id and the refusal message; the reason text is the daemon's own.

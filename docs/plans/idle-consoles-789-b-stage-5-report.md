# Stage 5 — A clean daemon stop saves every console's screen — Post-stage report

**Backlog items:** #755, ADR-0083 D6, D13
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed

- `crates/ralphy-daemon/src/session/manager/custody.rs` — `Custody::save_screens` writes
  `<consoles>/<record>.screen` for each console, sets `screen: true` on its entry and writes the record once;
  `Custody::saved_screen_text(record)` renders a saved screen through a fresh `Screen` of the saved size;
  `forget` deletes the entry's screen file; `screen_path` accepts only a plain record id (ASCII letters, digits,
  `-`, `_`, at most 128 bytes). `SessionManager::save_screens` takes each live console with a window record and
  builds its screen file under the `kept` lock.
- `crates/ralphy-daemon/src/serve.rs` — `shutdown_signal` also waits on SIGTERM on Unix (`terminate`);
  `save_at_stop` registers the manager in a `OnceLock<Weak<SessionManager>>`; `serve` holds a strong copy across
  the drain and calls `save_screens` after `serve_until_stopped` returns, before `serve` returns.
- `crates/ralphy-daemon/src/routes.rs` — `mod api_daemon`; `sessions_saved_at_stop` wraps the manager in its `Arc`
  and registers it; `area_routes` merges `daemon_routes()`.
- `crates/ralphy-daemon/src/routes/api_daemon.rs` (new) — `POST /api/daemon/stop`: logs who asked (the audit layer
  writes the `action` line with the actor), calls `serve::request_stop()`, answers `202`.
- `crates/ralphy-cli/src/daemon/stop.rs` — `ask_then_kill`, `ask_clean_stop`, `CLEAN_STOP_WAIT` (10 s): the daemon
  is asked first; it is killed only when it refused or did not exit within the wait. Test
  `clean_stop_tests::stop_asks_the_daemon_before_it_kills`.
- `crates/ralphy-cli/src/daemon/restart.rs` — `restart::stop` (used by `daemon stop`, `daemon restart`,
  `restart_if_running` and uninstall) kills through `stop::ask_then_kill`, after the pid is proven to be the
  daemon; the kill itself moved to `kill_daemon`.

## Gate results

- `cargo fmt --all --check`: pass. `cargo clippy --locked -p ralphy-daemon -p ralphy-cli --all-targets
  --all-features -- -D warnings`: pass.
- Stage tests (one nextest run): 5/5 pass; the custody, `serve::`, `daemon::stop` and `daemon::restart` tests
  also pass.
- jscpd (`--baseline-from-ref main --fail-on-new-clones 0 crates`): exit 0, no new clone.
- Verify script (oversized, complexity): run by the parent after the commit.

## Acceptance criteria audit

- C5.1 `save_screens_writes_each_console_screen` — pass.
- C5.2 `a_saved_screen_reads_back_as_its_text` — pass.
- C5.3 `the_stop_route_asks_for_a_clean_stop` — pass.
- C5.4 `stop_asks_the_daemon_before_it_kills` — pass.
- C5.5 `forgetting_an_entry_deletes_its_screen` — pass.
- Each was seen red under its own mutation (see the commit body).

## Deviations from plan

- A split commit before the stage commit (`refactor(daemon): move the custody tests to their own file`): the
  custody tests moved unchanged to `custody/tests.rs`, so the new code fits under 500 lines.
- `crates/ralphy-daemon/src/session/manager/custody/tests.rs` (outside the list): the three custody proofs live
  there, beside the other custody tests.
- `crates/ralphy-daemon/src/session/screen.rs` (outside the list, mechanical): the
  `cfg_attr(not(test), expect(dead_code))` on `Screen::size` is removed, because the screen file now reads the
  size in production code. The verify script's `assert_only_files_touched` will name these two files.
- The C5.4 logic lives in `stop.rs`, not `restart.rs`: `restart.rs` would pass 500 lines.

## Decisions

- **Screen file format** — shape: `<rows> <cols>\n` followed by the `Screen::snapshot` bytes, written with
  `write_owner_only`. Rejected: a size field in the custody entry — the custody schema is a fixed door of the plan;
  the bare snapshot — a reader cannot know the size the snapshot must be played into.
- **Who saves at stop** — a process-wide `OnceLock<Weak<SessionManager>>` set by `build_router` (first router
  wins), upgraded by `serve` before the drain. Rejected: a strong `Arc` in the static — the manager would never
  drop in tests that build many routers; a new `RouterDependencies` field — the router is also built by tests and
  `lib.rs::router` keeps its public signature.

## Surprises / notes

- The audit layer already writes an `action` line, with the actor, for every POST; the route adds only a
  `daemon.log` line.
- A daemon of an older build answers 404 to the stop route; the CLI then kills at once, as before.
- On Unix a daemon that serves only its socket is not reached over TCP: the ask fails and the kill follows.
- Stage 8 reads `Custody::saved_screen_text`; it carries a `cfg_attr(not(test), expect(dead_code))` until then.

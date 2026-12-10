# Stage 1 — The neighbor routes, the search and the hide marker — Post-stage report

**Backlog items:** #1128
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-e.md

## Files changed

- `crates/ralphy-daemon/src/neighbors.rs` (new): `Neighbor`, `NeighborSearch` (parallel asks, 300 ms per
  port, list kept 30 s), `hide_path_in`, `hidden_in`, `set_hidden_in`, `is_forwarded` (all five forward headers).
- `crates/ralphy-daemon/src/neighbors/tests.rs` (new): C1.6 and C1.7 over test listeners.
- `crates/ralphy-daemon/src/routes/api_neighbor.rs` (new): `GET /api/neighbor` and `GET /api/neighbors`.
- `crates/ralphy-daemon/src/routes.rs`: `RouterShared.neighbors` built from the range without the bound port, or
  from the test seam's ports; the routes are merged.
- `crates/ralphy-daemon/src/routes/guard.rs`: both routes on `LOGIN_ALLOWLIST`.
- `crates/ralphy-daemon/src/lib.rs`: `pub mod neighbors;` and the seam `router_with_neighbor_ports`.
- `crates/ralphy-daemon/tests/neighbors.rs` (new): C1.1–C1.5, with golden checks of both replies.
- `crates/ralphy-cli/src/daemon.rs`: the verb `hide-from-neighbors on|off`.
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs`: C1.8.
- `docs/ARCHITECTURE.md`: the neighbor rows of §7 and §9 cite the two routes; "planned" is gone.
- `docs/adr/0032-daemon-mode-supervised-launcher.md`: the S7 sentence.

## Gate results

- `cargo run -q -p xtask -- gate --fast`: pass (every row ok)
- `cargo nextest run -p ralphy-daemon --locked`: pass (1485 passed, 2 skipped)
- `cargo nextest run -p ralphy-cli --locked`: pass (890 passed, 2 skipped)
- `cargo nextest run -p xtask --locked`: pass (297/297)
- `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`: pass

## Acceptance criteria audit

- [x] C1.1–C1.7 pass in `cargo nextest run -p ralphy-daemon --locked`.
- [x] C1.8 passes in `cargo nextest run -p ralphy-cli --locked`.
- [x] C1.9 `every_cited_route_is_served` passes.
- [x] C1.10 no neighbor row of `docs/ARCHITECTURE.md` says "planned".

## Deviations from plan

- `crates/ralphy-daemon/src/auth/policy.rs` (consequence): `set_marker` became `pub(crate)` so the hide marker
  is written by the same function as the other store markers.
- `crates/ralphy-daemon/src/auth.rs` (consequence): re-exports `set_marker` inside the crate.
- `crates/ralphy-daemon/src/tests/agents_repos.rs` (consequence): the new `neighbor_ports: None` field.
- `crates/ralphy-daemon/ui-tests/fixtures/api-neighbor.json` (parent ruling): the shared reply file of the card.
- `crates/ralphy-daemon/ui-tests/fixtures/api-neighbors.json` (parent ruling): shared reply
  files written by the golden checks in `tests/neighbors.rs`; the port is masked.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` (parent ruling): a reader for each fixture that asserts
  the card is `{name, avatar, port}` and the list is `neighbors` of such cards.
- `crates/xtask/tests/ui_contract/shared_replies.rs` (parent ruling): one comment line counts the two new types
  with their files; `UNSHARED_BASELINE` stays 78.
- C1.5 (parent ruling): the test also sends `X-Forwarded-Proto`, `X-Real-IP` and `X-Forwarded-For`; dropping
  `x-forwarded-for` from the header list fails only that test.

## Surprises / notes

- The first verify run met one failure of `routes::ws_session::bridge::tests::watcher::a_lagged_receiver_sends_the_screen_again_from_a_new_offset`, a timing test this stage does not touch; it passed in the full daemon suite before the commit.

- Some checks share one rule, so one mutation fails more than one test: hiding (C1.2 and C1.4) is one
  marker read by the daemon's own route, and the answering port (C1.3 and C1.5) is one rule.
  marker read by B's own route. The `red:` lines in the commit body list every test each mutation failed.

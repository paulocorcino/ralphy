# Stage 3 — Discovery, engine states, the read route and the switch — Post-stage report

**Backlog items:** #1427, #1428
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-a.md

## Files changed

Three split commits come first: `routes.rs` (into `routes/dependencies.rs`), `dispatch/tests.rs` (into
`dispatch/tests/vendors.rs`) and `routes/ws_command.rs` (into `ws_command/preview_verb.rs`).

- `crates/ralphy-containers/src/`: `search.rs` (`EngineSearch`, the limits, one row per engine), `settings.rs` (`DOCKER_HOST`,
  the current Docker context, the usual addresses), `place.rs` (`Place`, one address), `state.rs` (`EngineState`,
  `EngineReason`), `answer.rs` (`FoundEngine::read`, `EngineAnswer`: the row of the route), `shown.rs` (`limited`, the ID of a
  Podman engine), `kind.rs` (`is_experimental`), `limits.rs` (`search`, 3 s).
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: `{{call}}` in a fixture is new in each answer.
- `crates/ralphy-containers/tests/`: `engine/search.rs`, and the Podman fixtures with a new ID per call and a list.
- `crates/ralphy-daemon/src/containers.rs`, `containers/setting.rs`: the one lazy search, kept 60 s, and the switch.
- `crates/ralphy-daemon/src/routes/api_containers.rs`: `GET /api/containers`.
- `crates/ralphy-daemon/src/routes/ws_command/containers_verbs.rs` and `dispatch/`: the verb `containers.enable`.
- `crates/ralphy-daemon/src/lib.rs`: `router_with_engines`. `serve.rs`: the search of this machine.
- `crates/ralphy-daemon/src/bin/daemon_engine_test_child.rs`, `tests/containers/`: the fake and the route tests.
- `crates/ralphy-daemon/ui-tests/fixtures/`: `api-containers.json`, `containers.enable.json`.
- `docs/adr/0105-…md` (D5, the ID of a Podman engine), `docs/ARCHITECTURE.md` (§4, §7, §9).

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

Each test was seen red alone, under the mutation that the commit body names.

- C3.1 to C3.5: met, through the public API and the fake.
- C3.2 covers both kinds: Docker by `info.ID`, Podman by the hash, with a new `info.ID` in each answer of the fake.
- C3.3: a listener at the `tcp://` address gets no caller but the control call of the test.
- C3.6: met with the real 60 s: only the clock of the daemon moves. Two reads at once share one search.
- C3.7: the golden is the real reply over three fakes and one remote address.
- C3.8: the test turns the view off, on and off again through `POST /api/command`.
- C3.9: a wrong bearer gets 401, a right one without `?local=1` gets 403, and no engine is called for either.

## Decisions

- **`reason` is a code, not a text:** `timed-out`, `refused`, `bad-answer`, `no-connection` with the state `not-reachable`;
  `not-on-this-machine`, `not-on-this-system` with `not-supported`. The other states need no reason. The states are `ready`,
  `no-access`, `stopped`, `socket-off`, `not-installed`, `not-reachable`, `not-supported`. Rejected: an English sentence from
  the crate; the page could not choose its text by it.
- **One optional field more than the plan's row: `endpoint`,** the address that failed, only when `DOCKER_HOST` or the Docker
  context names it (ADR-0105 D6 asks for it). It holds no user, no password and no path of a network address.
- **`id` is `null` for an engine that did not answer.** Rejected: a made ID; the verbs of phase C take an engine by its ID.
- **The ID of a Podman engine is `podman-<SHA-256 of Name and DockerRootDir>`.** Rejected: the two values as text; the folder
  holds the name of the account, and neither is in the list of D17.
- **"Not installed" beside another engine of its kind** has a row only when the operator's settings name that address. A usual
  address with nothing there would otherwise show a row beside each working Docker.
- **"Socket off"** is a missing Podman socket while `podman` is on the `PATH` and no other Podman address is known. The program
  is looked up and never started.
- **Failures of one kind with one state and one reason are one row,** except the refused addresses.

## Deviations from plan

Consequences outside the file list:

- `crates/ralphy-daemon/src/wording.rs`: the failures of the new verb.
- `assets/wording/daemon.json`: the texts of those failures.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: the row of `containers.enable`, and the new file of `file.preview` (in its split commit).
- `crates/ralphy-daemon/ui-tests/wb-containers.test.mjs`: a ratchet fails when no UI test reads a new golden; stage 4 extends it.
- `crates/ralphy-daemon/ui-tests/index.mjs`: the import of that test.
- `crates/ralphy-daemon/src/peer/cloud_sender/now_tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/peer/cloud_sender/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_restore/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/tests/agents_repos.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/tests/repo_budget.rs`: the new field `engines` of `RouterDependencies`.
- `crates/ralphy-daemon/src/tests/setup_push.rs`: the new field `engines` of `RouterDependencies`.

Other differences: the golden of the route is written by the integration test, not by a unit test in `src/`, because the real
reply needs the fake. The search does not try an engine tunnel to WSL containers: phase B adds it.

## Surprises / notes

- One read-only search of the operator's machine, with a temporary program that is removed: 0.2 s, one row for the two pipes of
  the Docker Desktop engine, and one row "stopped" for its Windows pipe. So with Docker Desktop in Linux mode the list always
  has a second row, "Docker with Windows containers: stopped". The plan asks for it; stage 4 can show it small.
- The page tells "no engine on this machine" from `state: "on"` with an empty `engines`.
- Not measured: the search on Linux or in WSL, and a real Podman engine. The run above was on Windows only.

## Noticed, not touched

- Two WSL distros of one computer can have the same host name and the same Podman folder. Their Podman engines then get one ID,
  and the join of phase D would show them as one engine.

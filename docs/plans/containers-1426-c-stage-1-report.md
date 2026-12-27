# Stage 1 — The detail route and the log follow — Post-stage report

**Backlog items:** #1431
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-c.md

## Files changed

- `crates/ralphy-containers/src/shown/detail.rs`, `detail/health.rs`, `detail/size.rs`: new. The detail type, field by field, its
  marks, and the cut at 1 MiB.
- `crates/ralphy-containers/src/detail.rs`, `logs.rs`, `logs/tests.rs`: new. `Engine::detail` and `Engine::follow_logs`.
- `crates/ralphy-containers/src/{limits,lib,shown}.rs`: `Limits::detail`, `Limits::log_tail`, the exports.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: `--logs`. With an API under 1.42 it answers as Podman 3.4.4 does.
- `crates/ralphy-containers/tests/engine/{detail,logs}.rs`, and an inspect document for Docker and one for Podman 3.4.
- `crates/ralphy-daemon/src/containers/ids.rs`: new. `EngineKey` and `ObjectId`, the shape checks for routes, verbs and channel.
- `crates/ralphy-daemon/src/containers/one.rs`: new. `Containers::detail`, and the client and the end of a log follow.
- `crates/ralphy-daemon/src/containers/followed.rs`, `containers.rs`: the client of one engine of the view.
- `crates/ralphy-daemon/src/routes/api_containers.rs`: `GET /api/containers/detail`.
- `crates/ralphy-daemon/src/mux/kinds/containers.rs`, `containers/logs.rs`, `containers/logs/batch.rs`: the `logs` level.
- `crates/ralphy-daemon/tests/containers/{detail,logs}.rs`, and the three goldens.

## Gate results

The verify script runs once, after this commit; its stamp holds the result. Before the commit: clippy, `complexity`,
`lint-added`, `typos`, `jscpd` and `oversized` passed, with the tests of the two reads.

## Acceptance criteria audit

Each new test was seen red alone among the tests of the containers code, under the mutation that the commit body names.

- C1.1 to C1.7: met by the tests the plan names.

## The wire, for Stage 2

- The detail reply is `{ daemon, engine, id, state, … }`. `state` is `ready` (with `container`), `no-container`, `no-engine`,
  `not-read` (with `failure: { state, reason?, code? }`, the words of the list) or `off`. Each has status 200. A malformed ID is
  400, and a daemon that is not this one is 404, both with the failure `containers-bad-target`.
- Every time is in seconds since the Unix epoch, as `created` of the list. Only `at` of a log line is the text of the engine.
- `containers.log.end` has the reason `ended`, `no-container`, `no-engine`, `engine-lost` or `off`. Then the daemon closes the
  channel with `done`. A malformed ID closes it with `refused`, and there is no end frame.
- A container that does not run gives its last 500 lines, then `ended`.

## Decisions

- **The output of the health check is a mark.** D17 does not list it. The last result is its time and its exit code.
- **The addresses of a container in its networks are left out.** D17 lists networks, not their addresses, and the list masks them.
- **Only the first word of the path is the program.** Docker for Windows containers can give the whole command line there.
- **The source of a volume is a mark too,** as every mount source in D17; its name is shown.
- **An object ID is the whole SHA-256.** Rejected: names and short IDs; both can move to another object. Volumes (phase F) have
  names, so they need a check of their own.
- **A follow is checked with a `ping`,** 10 s after it opens and then every 60 s, because the stream has no time limit.

## Deviations from plan

- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs`: consequence. A ratchet wants a UI test that reads each golden.
- `assets/wording/daemon.json`: consequence. The text of the entry below.
- `crates/ralphy-daemon/src/wording.rs`: consequence. The ratchet on free failure text wants each
  refusal from the catalog, so `containers-bad-target` is new. The verbs of Stage 4 can use it.

## Surprises / notes

- The first run of the verify script failed on that ratchet (`failure_free_text_matches_the_baseline`); the baseline is unchanged.
- **Podman 3.4.4 sends no headers before the first log line** (read in its source, `containers_logs.go`). The client's limit for
  headers would end the follow of a quiet container after 11 s, so a follow has no such limit. Not checked on a real Podman yet.
- Podman 3.4.4 gives a CPU limit as quota and period; the detail reads both forms.
- A line of a terminal container with no line end, such as a prompt, is shown when its end comes or when the container ends.
- `docs/ARCHITECTURE.md` §7 still calls the detail route and the log frames planned. A later stage of this phase edits that file.

# Stage 1 — Origin and network facts, and the reveal verb — Post-stage report

**Backlog items:** #1437, #1438
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-e.md

## Files changed

- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: D17 (build arguments, network facts, the reveal on a peer) and
  D18 (no label names a Dockerfile).
- `crates/ralphy-containers/src/origin.rs` (new): the engine reads behind an origin, and the search of the base image.
- `crates/ralphy-containers/src/shown/origin.rs`, `shown/origin/` (new): the layers, the rebuilt Dockerfile, the `RUN` head, the
  run command, the changes and the networks.
- `crates/ralphy-containers/src/shown/values.rs` (new): the values, in a text type whose `Debug` shows nothing.
- `crates/ralphy-containers/src/shown/size.rs`: moved out of `shown/detail/`, because three answers use it now.
- `crates/ralphy-containers/src/detail.rs`, `limits.rs`, `lib.rs`, `shown.rs`, `shown/detail.rs`: `Engine::reveal`, the 5 s limit
  of an optional part, the exports.
- `crates/ralphy-containers/tests/engine/origin.rs`, `tests/fixtures/origin/` (new).
- `crates/ralphy-daemon/src/containers/origin.rs` (new): the origin reply, and the rule for the path of a label.
- `crates/ralphy-daemon/src/containers/values.rs` (new): `Containers::reveal`.
- `crates/ralphy-daemon/src/containers/one.rs`, `said.rs`, `containers.rs`: one read (`OneRead`) for the detail and the origin.
- `crates/ralphy-daemon/src/registry.rs`: `holder_of`, the nearest project that holds a file.
- `crates/ralphy-daemon/src/routes/api_containers.rs`, `api_containers/on_peer.rs`: `GET /api/containers/origin`, here and on a
  peer, with the code of the detail route.
- `crates/ralphy-daemon/src/dispatch/`, `routes/ws_command/engine_verbs.rs`: `engine.container.reveal`.
- `crates/ralphy-daemon/tests/containers/origin.rs`, `reveal.rs` (new), `lost.rs` (the log of every thread), `relayed.rs`.
- `crates/ralphy-daemon/ui-tests/fixtures/`: `api-containers-origin.json`, `api-containers-origin--rebuilt.json`,
  `engine.container.reveal.json` (new).

## Gate results

The verify script runs after the commit; its result is in the return to the parent. Before the commit these were green: clippy
and rustdoc of the two crates, `oversized`, `complexity`, the format, `typos`, `jscpd`, the shared-reply UI tests, the tests of
`ralphy-containers` and the xtask ratchets.

One run of the whole daemon suite had one red test, `a_bearer_cannot_install_a_cloud_copy` (cloud storage, no file of this
stage). It was green in three runs alone after that.

## Acceptance criteria audit

- [x] C1.1 `a_rebuilt_dockerfile_marks_what_is_lost`, and `an_image_with_no_history_has_no_rebuilt_dockerfile`
- [x] C1.2 `a_rebuilt_run_command_masks_values`
- [x] C1.3 `a_label_path_outside_every_project_is_not_answered`
- [x] C1.4 `a_compose_file_in_a_project_is_named_by_its_project`
- [x] C1.5 `a_reveal_is_audited_without_a_value`
- [x] C1.6 `a_reveal_is_refused_on_a_plain_connection`
- [x] C1.7 `a_container_lists_its_network_neighbors`
- [x] C1.8 `a_run_line_hides_its_build_arguments`
- [x] C1.9 `a_peer_reveals_only_for_a_page`, and `the_values_of_a_peer_are_only_in_the_reply`

## Decisions

- **The reply of the origin** has the fields beside `state`, `daemon`, `engine` and `id`. It has one field more than the plan
  says, `networks` with the neighbors, for the Network tab. `changes` is `null` when the engine did not say it in 5 s.
- **The reply of the reveal** is `{ "status": "ok", "values": { environment, arguments, check, check_output, labels, mounts,
  truncated } }`.
- **A reveal in clear** is refused with the code `vault-secret-in-clear`, whose text fits. A new code would say the same.
- **The Dockerfile has no label.** It is named only when compose built the image and one of the two usual places has the file.
- **The run command** has the quotes of PowerShell on Windows and of a POSIX shell elsewhere. A bind source is a mark.
- **A path of a label that can be on another computer** (`\\server\share`) is refused before the file system is asked: the
  lookup alone would send the sign-in of the operator to that computer.

## Deviations from plan

Consequences, files outside the list:

- `crates/ralphy-daemon/src/dispatch.rs`: exports `EngineAction`.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the count of the verbs is 95.
- `crates/ralphy-daemon/src/dispatch/verb/class.rs`: the class of the new verb.
- `crates/ralphy-daemon/src/routes/api_peer.rs`: a relayed request is checked for a connection that may carry a secret.
- `crates/ralphy-daemon/src/routes/ws_command.rs`: the new name of the Engine action.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs`: each new shared reply is read by a UI test, as a ratchet asks.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: the ratchet knows where the reply of the new verb is written.

## Surprises / notes

- **A log test can miss a thread.** `Lines::of` sees only the thread of the test, and the files of the labels are looked for on
  another one. A mutation that logged the path stayed green. `Lines::of_every_thread` sees all of them. The older tests
  that use `Lines::of` were not changed.
- **Known limit, written in D17:** the classic builder, a `RUN` with no shell, and an argument whose value holds the text of a
  shell call. The end of that value is shown as the command.
- Docker 28.1.1 gives no aliases for a neighbor in its list, so `aliases` of a neighbor is empty there.
- The classic builder writes the hash of a copied file (`COPY file:<hash> /srv`), not its name.
- Checked with Docker 28.1.1 and images built with both builders from made-up values.
- `changelog.d/1437.md` is not written: the plan has one fragment for the phase, and this stage does not list it.
- `docs/ARCHITECTURE.md` does not name the new route and verb yet; the plan gives that to a later phase.

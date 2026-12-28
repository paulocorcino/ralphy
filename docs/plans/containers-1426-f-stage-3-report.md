# Stage 3 — Removal verbs and the pull console — Post-stage report

**Backlog items:** #1440, #1441
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-f.md

## Files changed

The engine crate (`crates/ralphy-containers/`):

- `src/removal.rs` and `src/removal/{seen,blocked,plan,progress,run,containers,steps}.rs` (new): the
  plan, the checks that the plan and the removal share, and the removal.
- `src/reference.rs`, `src/pull.rs` (new): the grammar of an image name, and the argv of the pull.
- `src/{lib,operation,shell,shown,shown/objects,wsl}.rs`: parts that the removal uses.
- `src/bin/engine_test_child.rs`, `src/bin/engine_test_child/world.rs` (new): a fake engine whose
  objects can go, with the refusals that were measured.
- `tests/engine/main.rs`, `tests/engine/removal.rs`, `removal/{plan,run}.rs` (new).

The daemon (`crates/ralphy-daemon/`):

- `src/containers/removal.rs`, `src/containers/pull.rs` (new), `src/containers.rs`, `containers/ids.rs`.
- `src/routes/api_containers/removal.rs` (new), `api_containers.rs`, `api_containers/on_peer.rs`: the
  route of the plan, here and on a peer.
- `src/dispatch/{engine,verb,argv}.rs`, `verb/all.rs`, `tests/engine.rs`,
  `src/routes/ws_command/engine_verbs.rs`: the three verbs.
- `src/routes/ws_session.rs`, `ws_session/{console_launch,relay}.rs`: the open of a pull.
- `tests/containers/{removal,pull}.rs` (new), `main.rs`; four goldens in `ui-tests/fixtures/`.

Documents: `docs/research/containers-spike-0105.md` (part G), `docs/adr/0105-*.md`,
`docs/ARCHITECTURE.md`.

## Gate results

- `cargo nextest run -p ralphy-containers -p ralphy-daemon -p xtask --locked --retries 2`: 3074 of 3074
  passed, 3 skipped, no retry.
- clippy, clippy for Linux, rustdoc with `-D warnings`, fmt: pass.
- `oversized`, `complexity --base main`, `ui-copy`, `changelog --check`, `lint/gate.py added`: pass.
- tsc, oxlint, oxfmt, jscpd, typos, taplo, markdownlint, `node --test ui-tests`: pass.
- Each new test was seen red under a mutation; the commit body has the list. There are 30 new
  tests. For three of them (`two_removals_of_one_container_do_no_harm`,
  `a_removal_answers_what_is_gone_and_what_is_kept`, `only_an_operator_removes_and_only_in_the_shape`) the
  mutation fails one more new test.

## Acceptance criteria audit

- [x] C3.1 `a_removal_plan_lists_exactly_what_goes`
- [x] C3.2 `a_named_volume_is_never_selected`
- [x] C3.3 `an_image_in_use_is_refused_with_its_containers`
- [x] C3.4 `a_compose_project_is_removed_by_its_labels`
- [x] C3.5 `a_removal_takes_only_what_was_confirmed`
- [x] C3.6 `a_half_done_removal_says_what_is_gone`
- [x] C3.7 `a_bad_image_reference_starts_nothing`
- [x] C3.8 `each_removal_writes_one_audit_line`
- [x] C3.9 `the_pull_argv_is_fixed_for_each_engine`

## Deviations from plan

Files outside the list of the stage, with no other choice than to change them:

- `crates/ralphy-daemon/src/dispatch.rs`: the verb type is exported (see Decisions).
- `crates/ralphy-daemon/src/dispatch/verb/class.rs`: the class of the new verb variant.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the count of the verbs.
- `crates/ralphy-daemon/src/session/manager/ephemeral.rs`: the ephemeral console holds a pull too.
- `crates/ralphy-daemon/src/routes/ws_session/pull.rs`: new: the launch of a pull.
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs`: the open has one more shape.
- `crates/ralphy-daemon/src/routes/ws_session/peer_console.rs`: the relay of a shell now takes a pull too.
- `crates/ralphy-daemon/src/routes/audit_layer/relayed.rs`: the audit line names the engine and the image.
- `crates/ralphy-daemon/src/tests/peer_session_query.rs`: its literals have the new field.
- `crates/ralphy-daemon/src/wording.rs`: `containers-bad-image` and `containers-too-many-pulls`.
- `assets/wording/daemon.json`: the words of these two.
- `crates/ralphy-daemon/assets/ui/wb-containers-removal-wire.d.ts`:
  new: the types of the replies, which the ratchets ask for.
  There is no view yet.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the replies of the verbs.
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: the reply of the route.
- `crates/ralphy-daemon/ui-tests/wb-containers-removal.test.mjs`:
  new: each golden needs a UI test that reads it.
- `crates/ralphy-daemon/ui-tests/index.mjs`: it imports that test.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: the rows of the new verbs.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the new types; version 7 stays, with the reason.
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: the parent asked for it.
- `docs/ARCHITECTURE.md`: the parent asked for it.
- `docs/research/containers-spike-0105.md`: the parent asked for it (part G).

Not done:

- No changelog fragment: the plan gives it to Stage 4.

## Decisions

- **The verb type.** The eight verbs of an engine are one variant, `Verb::Engine(EngineAction)`. With
  three more variants, three functions passed the limit of 100 lines, and the family already had this
  type.
- **`target` in a verb is the ID of the target:** the ID of a container, the name of a project or the ID
  of an image. The verb itself says which one, so there is no second field.
- **Fields beside those of the plan:** an item has `tags`, `used_by` and `goes_with`; a kept item has
  `used_by`, `engine_text`, `stopped` and `tags_gone`; the reply has `unknown`.
- **An image is confirmed with its tags.** When they are not exactly those of the engine now, it stays.
- **A volume that goes with a `--rm` container** is `selected` and not `offered`, with `goes_with`. When
  the verb does not name it, the container is not stopped.
- **`--volumes-from`:** nobody can tell who made such a volume. It is not selected, and a container made
  with `--rm` that has one is not offered.
- **An image that another image is built on** is not offered on any engine. Docker and Podman would
  remove it and keep the other one.
- **The networks of the engine itself** (`bridge`, `host`, `podman` and others) are in no plan.
- **Limits:** 500 items, 100 tags of an image, 50 s for a removal, four pulls in one daemon.

## What the real verbs did

One daemon for Docker and WSL containers and one in WSL for Podman, each with a scratch store. On each
engine, and after each verb, the lists of the engine had lost exactly what `removed` named:

| Case | Docker 28.1.1 | `wslc` 3.0.5 | Podman 3.4.4 |
| --- | --- | --- | --- |
| Container, its volume with no name, its network; the named volume stays | yes | yes | yes, not running |
| Image that a container uses | kept, `used-by` with the name | the same | the same |
| Container, named volume and image with two tags, all confirmed | yes | yes | yes |
| Project; a project with a longer name stays | yes | yes | yes, not running |
| `--rm` with only the container confirmed | kept, still runs | the same | the same |
| `--rm` with its volume confirmed | both gone | the same | the same |
| Pull of `registry.k8s.io/pause:3.9`, then its removal | yes | yes | yes |

Each daemon wrote one audit line for each verb (9 of 9). Docker and Podman hold what they held before,
and so does `wslc`; the ID of its `bridge` network is new, because the session VM started again.

## Surprises / notes

- Podman 3.4.4 did not start a container on a new network ("CNI network not found"), so its containers
  with a network were created and not running.
- No engine refuses the removal of a network that only stopped containers use, or of a tag that moved to
  another image. Only the read right before the call protects them. A short time stays between the two.
- After an API removal of a WSL network, its name stays in use until the session VM starts again. That
  is why the program removes networks and volumes there.
- Podman ignores `noprune`: the parents with no tag go with an image. They are in the plan.
- An older peer does not know `engine_pull` and would open a plain console. No release has the shell or
  the pull, so nothing was built for it.

## Noticed, not touched

- The text of `containers-not-sent` says "nothing was sent to the container". For an image or a project
  the word "container" is not right. Stage 4 shows this text, so it can choose the words.

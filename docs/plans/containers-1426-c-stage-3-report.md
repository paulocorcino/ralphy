# Stage 3 — Start, stop and restart: the Engine verbs — Post-stage report

**Backlog items:** #1434
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-c.md

## Files changed

- `crates/ralphy-containers/src/operation.rs`: new. `ContainerOperation` and `Engine::operate`.
- `crates/ralphy-containers/src/{limits,client,lib}.rs`: `Limits::operation` (20 s), and the exports.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: answers 204 to an operation on a container it has.
- `crates/ralphy-containers/tests/engine/{main,operations}.rs`: the two tests of the operations.
- `crates/ralphy-daemon/src/dispatch/engine.rs`: new. `Verb::container_operation` and `EngineTarget`.
- `crates/ralphy-daemon/src/dispatch/{verb,argv,tests}.rs`, `verb/{all,class}.rs`, `tests/engine.rs`, `dispatch.rs`: the class
  and the three verbs.
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs`: new. The refusals, the audit line, the call, the reply.
- `crates/ralphy-daemon/src/routes/audit_layer/verb_line.rs`: split from `audit_layer.rs` in its own commit, then `engine_event`.
- `crates/ralphy-daemon/src/audit/event.rs`: `engine` and `target`.
- `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json`: seven failures, `containers-…`.
- `crates/ralphy-daemon/tests/containers/{main,operations}.rs`, and one golden for each verb.
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts`: new. Which buttons a state offers, and the call.
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.{ts,part.html}`, `globals.d.ts`: the buttons, the error line, the replies.
- `crates/ralphy-daemon/ui-tests/wb-containers-actions.test.mjs`: new, in the barrel. `wb-containers-page.mjs`: the page of the
  pane's tests, taken out of `wb-containers-detail.test.mjs` so that both files use it.
- `crates/xtask/tests/ui_contract/reply_fields.rs`, `ratchets/peer_reply_pin.rs`: the flat replies, the new hash at version 7.
- `docs/ARCHITECTURE.md`: §5 has a row for the class. §7 also says now that the detail route and the logs are built, as §9 does.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

C3.1 to C3.6: met by the tests the plan names. Each new test was seen red under the mutation that the commit body names.

## Decisions

- **The engine's own error text is not shown.** The step asks for it, but the text of an engine can quote an argument or a mount
  path, which D17 hides, and the plan's invariants put the ADR first. `EngineError` already holds no text. The page shows the
  cause from the catalog, with the HTTP status when the engine refused. The cost: "port is already allocated" reads
  `the engine refused it with error 500`. A closed list of known causes could be added in `ralphy-containers`.
- **One limit, 20 s, for all three operations.** A container with a longer stop time of its own goes over it: the page then says
  that the engine may still do it.
- **`target` is the container's ID when this daemon has not listed it yet.** An empty field would name nothing.
- **A refused request writes a line too,** with the verb only, as every other verb that is refused.
- **A verb that names another daemon is refused** as `containers-bad-target`, until phase D relays it.
- **After an operation the daemon marks the engine as changed,** because a limited engine may send no event.
- **The page shows only the buttons that the state offers,** all disabled while one runs. `dead`, `removing`, `stopping` and an
  unknown state offer none. `paused` and `restarting` offer Restart and Stop.
- **An operation belongs to its container.** Another container can be changed at the same time. An error that comes after the
  operator selected another container is not shown; the state of the container is.

## Deviations from plan

- `crates/ralphy-daemon/src/containers.rs`: consequence. The names of the last list are kept here for the audit line.
- `crates/ralphy-daemon/src/containers/operate.rs`: consequence. The clients of the engines are private to this module.
- `crates/ralphy-daemon/src/containers/one.rs`: consequence. `client` is used by `operate.rs`.
- `crates/ralphy-daemon/src/dispatch.rs`: consequence. The module line and the export of `EngineTarget`.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: consequence. The two counts of the registry, 91 to 94.
- `crates/ralphy-daemon/src/mux/kinds.rs`: consequence. `CommandCtx` has the engines.
- `crates/ralphy-daemon/src/routes/api_command.rs`: consequence. The same field.
- `crates/ralphy-daemon/src/routes/ws_command/quota_verbs/tests.rs`: consequence. The same field.
- `crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs`: consequence. The same field, in its tests.
- `crates/ralphy-daemon/src/routes/ws_command/tests.rs`: consequence. The same field.
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css`: consequence. The line of the buttons and the color of the error.
- `docs/design-system/detail-pane.md`: consequence. The entry of the component has the buttons and their states.
- There is no `is_engine`: `container_operation` says the same and gives the operation. C3.1 checks that it agrees with the class.

## Surprises / notes

- `/api/peer/command` answers an Engine verb `unknown repo`, writes no audit line and asks no engine. Phase D adds the relay there.
- Not checked in a browser: the place of the buttons in the header, and the phone. Stage 5 does it.
- Not checked on a real engine: the three operations. The probe of the crate stays as it was.
- Not from this stage: `docs/design-system/container-row.md:77` fails markdownlint (MD060, a table pipe that is not aligned). No
  stage gate runs markdownlint, but `gate --fast` does.

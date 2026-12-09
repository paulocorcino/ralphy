pass-with-notes

## Reviewer verdict
Light review, diff 796eca74..b9e36ac9: pass-with-notes.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `crates/ralphy-cli/src/host/pair/tests/add_windows.rs:45` `peer_port == 7259`; `:46` `peer_socket == None` | pass |
| C1.2 | `crates/ralphy-cli/src/host/pair/tests/add_socket.rs:33` `peer_port == 0`; `:34-37` the socket path | pass |
| C1.3 | `crates/ralphy-daemon/tests/ws_peer/peer_handshake.rs:168` `Refused`; `:172-178` names both ids | pass |
| C1.4 | `changelog.d/1129.md:2` `kind: feature` | pass |

Scope matches the Files list; no production code changed. The parent's ruling on `peer/client.rs:102-105` holds:
`classify_self_dial` covers the Windows daemon and its WSL peer on one machine, and `--port` still wins.

Findings:
1. `crates/ralphy-daemon/src/peer/client.rs:104` (nit): the message could say that `ralphy daemon install --port <n>`
   makes the change permanent. Correct as written.
2. `peer/client.rs:86` (none): "Both daemons default to `DEFAULT_PORT`" is still true.
3. Plan Context (note): no comment in `peer.rs`, `peer/*.rs` or `peer/client/*.rs` assumes one daemon per Windows
   host; nothing in scope is left.
4. Stage report (note): it still names the reword as a decision for the parent; the ruling is recorded here and in
   the End-to-end summary.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `peer/client.rs:104` | nit | nice-to-have | no | - | wording only; correct today |
| `peer/client.rs:86` | none | nice-to-have | no | - | true |
| plan Context | note | nice-to-have | no | - | no such comment exists |
| stage report | note | nice-to-have | no | - | recorded in the summary |

## Fixes applied
None.

## Resolved by the parent
- Does `client.rs:104` need a reword? No: the text is a user message, not the comment the plan meant, and it stays
  true after phase A because `--port` still wins over the stored port (run log, Stage 1 `integrated`).

## Pending
None.

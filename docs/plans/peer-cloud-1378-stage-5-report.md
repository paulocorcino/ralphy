# Stage 5 — The ADE: the Peers section, pending in the vault modal, and the Restore targets — Post-stage report

**Backlog items:** #1381, #1382, #1383
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** peer-cloud-1378.md

## Files changed
- Split commit first (parent ruling): `crates/ralphy-daemon/src/routes/api_cloud_storage/vault_routes.rs`
  — new, `restore_routes` (copies, targets, install, open, restore-entry, delete) and
  `main_side_routes`, moved out of `api_cloud_storage.rs` with no change of behavior.
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` — `SpaceBody` gains an optional
  `daemon_id`; `space_route` relays to `peer_rows::space_on` for a peer id, else `space_here`;
  `SpaceReply` and `SPACE_PATH`; `FleetReply.peers` is `Vec<peer_rows::PeerReply>`; the old
  `PeerReply { connection }` and `peer_states` are gone.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs` — new: `PeerReply { daemon_id,
  name, cloud }`, `PeerCloud` (`served`, `own-connection`, `sent-by`, `no-answer`, `update`),
  `RowVault`, `peer_rows` (one `PeerJoin::ask` of `/api/cloud-storage/main/vaults`, rows sorted by
  name), `cloud_of`, `listed`, `space_on` (posts `{"vaults"}` to the peer's own space route through
  `restore_peer::relay`, then forgets the kept vault list of that peer).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs` — new: C5.1–C5.3, five fake
  peers on loopback and a real peer daemon for the switch.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json` — regenerated: the five peer rows;
  the local connection is now the in-memory adapter's (`memory`).
- `crates/ralphy-daemon/assets/ui/wb-cloud-peers.ts` — new helper module (not an Alpine component):
  `PeerCloud` / `CloudPeer` types, `peerText`, `hasSwitch`, `switchOn`, `setPeerSpace`.
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` — the per-peer connect, code and QR methods
  are gone; `hasPeers`, `peerLine`, `peerSwitchShown`, `peerSwitchOn`, `togglePeer`; the poll
  waits only for this daemon's code.
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` — the Peers block (heading, help
  text, one row per peer with its state and, for a served peer, its switch) in place of the
  `cloud-peer` rows with Connect.
- `crates/ralphy-daemon/assets/ui/wb-api.ts` — `GET /api/cloud-storage/targets` and its reply type;
  the comments of the reply, the install (403) and the space body (`daemon_id`).
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` — `pendingSince` from `pending_since`;
  `pendingText`; the row says "Pending since <local time>" after a failure and before a send.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` — the kind `cloud-no-sender` in the union
  and the three exhaustive switches ("A vault waits to be sent", action none, no dot).
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.ts` — `RestoreTarget`, `TargetsReply`,
  `targetKey`, `targetName`; the targets come from `GET /api/cloud-storage/targets` (`places`); the
  vault ids are read for this daemon's targets only; a target is keyed as a project row is
  (`<peer id>/<slug>` on a peer), so the empty vault modal's fixed repo still matches; install posts
  `daemon_id` for a peer target; 403 says to open the vault on its peer first.
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.part.html` — the target options by `targetKey(t)`.
- `crates/ralphy-daemon/assets/ui/wb-cloud-opened.ts` — `NO_GRANT_TEXT`, `targetFields`;
  `sendEntry(host, to, entry, overwrite)` posts `daemon_id` for a peer target; 403 text.
- UI tests: `wb-cloud-peers.test.mjs` (new, C5.4, C5.5, imported in `index.mjs`);
  `wb-cloud-storage.test.mjs` (the per-peer connect test dropped, the account text);
  `wb-cloud-storage-reply.test.mjs` (the fields of the peer rows); `wb-vault-cloud.test.mjs` (C5.6);
  `wb-attention-cloud.test.mjs` (C5.7); `wb-cloud-restore.test.mjs` (the fetch double answers the
  targets; C5.8 over `fixture("api-cloud-storage-targets")`, C5.9).
- `changelog.d/1378.md` — new, `kind: feature`.

## Gate results
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 1989 passed, no retry needed.
- `cargo nextest run --locked -p xtask` (ratchets): 298 passed.
- `node --test crates/ralphy-daemon/ui-tests`: 2067 passed.
- `gate --fast` before the commit: every row ok except `oxfmt` (one file) and `ratchets`
  (`cited_routes`, `shared_replies`: the space route was registered through the `SPACE_PATH`
  constant, so the ratchets did not see its path); both fixed (`.route` takes the literal again)
  and rerun green. The verify script runs `gate --fast` again after the commit.
- `oversized --check`, `cargo fmt --check`, `changelog --check`: clean.

## Acceptance criteria audit
- C5.1–C5.3: each test passes and was seen red alone under one mutation (commit body).
- C5.4–C5.9: each UI test passes and was seen red alone under one mutation; the full UI suite ran
  under each mutation and only the new test failed.
- C5.10: `cargo run -q -p xtask -- changelog --check` passes with `changelog.d/1378.md`.

## Decisions
- **A peer row is `served` when its vault list names no holder or this daemon.** A peer whose
  claim nobody holds yet is one this daemon will claim. Rejected: a sixth state "not claimed" —
  the plan fixed five states, and the next claim (60 s) makes it served.
- **Any answer that is not 200 or 404, or a vault list that does not parse, is `no-answer`.**
  Rejected: passing the status on — the row has one sentence, and the operator's action is the same.
- **The peer rows are sorted by name, then id.** The peers folder is read in directory order,
  which differs between file systems; the page and the golden fixture need one order.
- **The Peers part is a helper module, not an Alpine component.** It reads the one reply the
  section already holds, so `main.ts`, `shell_modules.rs` and `DESIGN-SYSTEM.md` do not change (the
  rows reuse `set-row`, `cloud-state` and a checkbox label). Rejected: a `wbCloudPeers` component —
  it would read `GET /api/cloud-storage` a second time.
- **The switch relay reuses `restore_peer::relay`** (post, then pass on the peer's reply as
  `SpaceReply`, or its status). Rejected: a copy of `peer::change_on` — one rule in two places, and
  jscpd fails a new copy.
- **"Pending since" is shown before a send time and after a failure.** A change that waits is newer
  than the last send; a failure carries its own reason.
- **A restore target is named by `label`, and on a peer `label on host`.** The targets reply has no
  folder path, so the install and restore notes name the project, not the folder.

## Deviations from plan
- `crates/ralphy-daemon/src/routes/api_cloud_storage/vault_routes.rs` — new, in the split commit
  `refactor(daemon): split api_cloud_storage.rs by the routes of a vault` (parent ruling).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer.rs` — consequence: `VAULTS_PATH`,
  `peer_named` and `relay` become `pub(super)`, so the peer rows and the switch relay use the one
  path, the one peer lookup and the one relay.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs` — consequence: the golden check of
  `api-cloud-storage` moves to C5.1 (two tests cannot write one fixture with two values).
- Not changed though listed: `assets/ui/main.ts`, `src/tests/shell_modules.rs`,
  `docs/DESIGN-SYSTEM.md`, `wb-vault-dialog.part.html`, `fixtures/api-cloud-storage-space.json`
  (the Peers part is no component; the modal line uses the existing `text()` binding; the space
  reply did not change).

## Surprises / notes
- The fixture's local account is `memory` (the in-memory adapter): C5.1 needs a connected main
  daemon, and `TestPort` is private to the other test module.
- A peer with its own connection can be the holder of another peer's claim: C5.1's `sent-by` peer
  names the `own-connection` peer ("Laptop"), which is the real shape of a second main daemon.
- `LOCAL_PATH` (`/api/cloud-storage?local=1`) is now read by no daemon; only `peer::change_on`
  forgets it, and its doc comment now says what it is. The connect and disconnect relay stays.
- A route path must be a literal in `.route(...)`: the `cited_routes` and `shared_replies`
  ratchets read the literal, so `SPACE_PATH` serves only the relay.

## Noticed, not touched
- `POST /api/cloud-storage/install` for a peer relays up to 27 MiB with a 30 s limit, but the page's
  default read deadline is 20 s (`READ_DEADLINE_MS`, `wb-api.ts`): a large vault on a slow peer may
  show a stall before the daemon answers. A `ROUTE_DEADLINE_MS` entry for the install would fix it.

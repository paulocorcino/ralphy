# Cloud storage keeps copies of Ralphy's files in an account the operator owns

Status: accepted
Kind: structural
Protects: recoverability, extensibility

Amended by ADR-0109 (proposed): D8, the refresh token is a sealed secret of the store; the adapter receives a read and a write bound to it, and a token that does not open is `Refused`.

Amends ADR-0092 (D3: a vault may move to another host by a restore from a
**cloud copy**; D2: the plain header carries the vault id) and ADR-0072 (D7:
the storage provider's refresh token; D8: an opt-in to cloud storage is the
operator's consent to send; D9: the storage provider may receive the
operator's labels). Amended 2026-12-14: a peer with no connection sends
through its main daemon (see the amendment at the end). Amended 2026-12-15:
Send now in the vault modal, also on a peer checkout, and the first copy of
a peer vault.

## Context

A **vault** is one age file at the root of a **checkout** (ADR-0092 D2). Its
only copy away from the host today is the one the operator commits to the
forge. An operator with many vaults wants a copy that stays current outside
the machine, and wants to restore it on a new machine, into the same project
or into another one. The operator in this decision has a Gmail account and
no payment card, so the first **storage provider** must be free with no
billing account. The capability must serve other features later, and a
second provider (for example one that speaks the S3 API) must reuse the same
verbs.

Facts read in Google's documentation on 2026-12-12:

- The OAuth device flow ("TV and Limited-Input Device Applications") allows
  the scopes `drive.file` and `drive.appdata`, and not `drive`. It needs a
  client of the type "TVs and Limited Input devices". Google states that
  such an app "cannot keep secrets", so the client secret is not a secret.
  (developers.google.com/identity/protocols/oauth2/limited-input-device)
- `drive.file` is a non-sensitive scope. An app with only non-sensitive
  scopes does not need app verification. To show its name and logo on the
  consent screen it needs brand verification.
  (developers.google.com/workspace/drive/api/guides/api-specific-auth;
  support.google.com/cloud/answer/13463073)
- A refresh token issued while the app is in Testing status expires in 7
  days. A refresh token expires after 6 months unused, when the user revokes
  the app, and past 100 tokens per account and client.
  (developers.google.com/identity/protocols/oauth2)
- Drive API v3 has no `etag` and documents no `If-Match` on `files.update`.
  A file has the output-only fields `version` and `headRevisionId`. So a
  conditional overwrite is not possible on Drive.
  (developers.google.com/workspace/drive/api/guides/v2-to-v3-reference)
- Drive keeps a purgeable revision about 30 days, or fewer when a file
  passes 100 revisions. (…/guides/manage-revisions)
- The Standard Tier of the Drive API is free. Over quota, an upload fails
  with 403 `storageQuotaExceeded`; the 15 GB of a Gmail account are shared
  with Gmail and Photos. (…/guides/limits; …/guides/handle-errors)

Not confirmed by any page: whether a `drive.file` file that one
installation created is visible to another installation of the same client
for the same Google user. Restore on a new machine depends on it (D14).

The daemon links its outside products itself today (`ralphy-telegram` in
`crates/ralphy-daemon/Cargo.toml`), and `DaemonConfig`
(`crates/ralphy-daemon/src/lib.rs`) carries no adapter. The forge is not an
extension point until a second forge is real (ARCHITECTURE.md §6).

## Decision

**D1. Cloud storage is an extension point with a port and adapters.** The
port is the leaf crate `ralphy-cloud-storage`: one trait, neutral types and
errors, in the words of CONTEXT.md. Each storage provider is one adapter
crate; the first is `ralphy-storage-gdrive`. Nothing outside an adapter
names a provider's ids, scopes, URLs or OAuth fields. This differs from the
forge on purpose: the operator decided that a second provider must reuse the
verbs, and the vault is the first of several features that will use them.

**D2. The composition root gives the adapter to the daemon.** `ralphy-cli`
builds the adapter and passes it in `DaemonConfig` as
`cloud_storage: Option<Arc<dyn CloudStorage>>`. The daemon depends on the
port and never on an adapter crate. The trait is synchronous; the daemon
calls it in `spawn_blocking`, and an adapter uses `ureq`, as the Telegram
client does. No `reqwest`.

**D3. The verbs are create-only.** The port has `connect`, `disconnect`,
`status`, and for files `create(space, key, bytes, meta)`, `list(space,
prefix)`, `get`, `stat` and `delete`. There is no overwrite verb and no
conditional write: every send creates a new object. A key holds the UTC
time, the host and a random part, so two keys never collide even where the
provider does not enforce unique names (Drive does not).

**D4. The layout belongs to Ralphy.** The provider holds a root `Ralphy/`
with `layout.json` (the layout version, written once) and one folder per
**cloud space**, `Ralphy/<space>/`. Inside a space, each **cloud copy** has
the folder `<copy-id>/`, with `meta.json` (label, origin host, dates) and
its versions. No file is written by two daemons: there is no shared index,
and the list of copies comes from `list` and each `meta.json`.

**D5. Only protected bytes leave the host.** A feature sends bytes that are
already encrypted or that hold no secret. The port does not encrypt. The
vault sends the `.ralphy.vault` file as it is. A label in `meta.json` is
plain text: the checkout's folder name, its remote and the host name.

**D6. One provider and one connection per daemon.** A daemon has at most
one storage provider connected. Each **peer** connects its own; the main
daemon never sends a peer's files.

**D7. The connection uses the device flow only.** Settings → Cloud storage
shows a short code, a button that copies it and opens the provider's page,
and a QR code of that page. It works from any device, through a tunnel and
for a peer, because nothing is redirected to the daemon. The client id and
client secret are embedded in the adapter; they are not secrets. The
daemon refreshes the token at least once a month, so 6 months of no change
do not lose the connection. Disconnect revokes the token and deletes it; it
deletes nothing in the provider.

**D8. The refresh token is a secret Ralphy owns.** The adapter keeps it in
the daemon store (`~/.ralphy`), owner-only, under ADR-0072 D7. The daemon
gives the adapter the store path, and no other part of the daemon reads the
token.

**D9. The vault space: one cloud copy per vault id.** The vault's plain
header carries a **vault id**, a random UUID made with the vault. The
header becomes `RALPHY-VAULT 2`; a daemon reads version 1 and writes the
id at the next write. The vault id is the copy id, so a vault sends to the
same cloud copy from any clone or machine. These rules live in
`ralphy-daemon/src/vault/cloud.rs`, not in the port.

**D10. The vault sends after each capture.** With the space turned on in
Settings (one opt-in per daemon), the daemon sends a vault about 60 s after
its last new version (ADR-0092 D9), and on the manual button. The vault
modal of a checkout can exclude it. The modal shows the state: sent and
when, pending, or failed.

**D11. Versions, history and conflicts.** Each send creates
`<copy-id>/versions/<utc>-<host>-<random>.vault`, with the version it was
made from in its metadata. The newest version is current. A daemon keeps
the 5 newest versions and deletes older ones. Two versions made from the
same parent are a conflict: both are kept, and an attention request names
it until the operator picks one or restores entries from the other.

**D12. Restore: install or open, into any checkout.** Settings → Cloud
storage → Restore lists the cloud copies by label, with their versions and
conflicts. The operator picks a copy and a target: any registered checkout
(the one with the same vault id is selected first) or another folder. The
two actions are:

- **Install** writes the file as the target's `.ralphy.vault`; an existing
  vault is kept first as `.ralphy.vault.bak-<date>`. It needs no password.
- **Open without installing** opens the copy read-only, and the operator
  restores single entries with ADR-0092 D15.

There is no merge of two vaults. The vault modal of a checkout with no
vault also offers "Restore from cloud", with the target fixed.

**D13. Ralphy never deletes a cloud copy on its own.** The only automatic
deletes are the rotation of D11 and a conflict version after the operator
resolves it. Removing a checkout, deleting its vault or excluding it stops
the sends and keeps the copy. The operator deletes a copy from the Restore
list, with a confirmation. A full quota fails the send, raises an attention
request, and is tried again at the next send.

**D14. A spike comes before the build.** Before code beyond the spike, a
test shows that a second installation of the same client, signed in as the
same Google user, lists and reads the files the first one created with
`drive.file`. If it fails, this ADR is amended before any build (the
options are `drive.appdata` with the same test, or a picker).

## Consequences

- The daemon gets its first outside call that the composition root injects.
  A second provider is a new adapter crate and one line in `ralphy-cli`.
- A vault now leaves the host on its own once the operator opts in. ADR-0072
  D8 is amended for that (see its amendment of 2026-12-12).
- The storage provider learns project names and host names from labels.
  The content stays encrypted.
- Brand verification of the Google project is an operator task before
  release, so the consent screen shows Ralphy's name.

## Considered options

- **One concrete Drive crate that the daemon links, no trait.** It follows
  the Telegram and forge precedent and costs less now. Rejected by the
  operator: the second provider is planned, and the daemon must not know a
  vendor.
- **An overwrite with a revision check.** Drive v3 cannot do it atomically,
  so a send could erase another. Immutable versions make every send safe on
  every provider.
- **Drive's own revisions as history.** They expire and do not exist in the
  same form on other providers.
- **The loopback redirect.** It reaches the browser's machine, not the
  daemon's, so it fails from a phone or a tunnel.
- **The repo id as the copy id.** It is per daemon registry, so a new
  machine has other ids.

## Compliance

- D1: checked by `only_the_storage_adapter_names_a_google_url`
  (`crates/xtask/tests/crate_dependencies.rs`).
- D2: checked by `core_and_adapters_keep_their_dependency_edges`
  (`crates/xtask/tests/crate_dependencies.rs`): `ralphy-daemon` does not
  depend on any `ralphy-storage-*` crate, `ralphy-cloud-storage` is a leaf,
  and no adapter depends on another.
- D3: checked by the port's type: the trait has no overwrite method.
- D4: not checked by code: manual, reviewed in the PR of the layout.
- D5: not checked by code: the port cannot see whether bytes are encrypted.
- D6, D7, D10, D12, D13: not checked by code: behavior tests of each slice.
- D8: checked by the D7 tests of ADR-0072 once the token is on their list
  (to be added with the slice of the connection).
- D9: checked by a test that reads a version 1 file and writes version 2
  (to be added with the slice of the header).
- D11: not checked by code: behavior tests of the vault space.
- D14: not checked by code: a live test against a Google account.

## Amendment 2026-12-14 — accepted after the build

The six slices of epic #1324 are in `main`. The build decided three points
that the text above leaves open:

- D11: a pick deletes only the tip version of the side that lost. When that
  side made more than one version after the split, the conflict shows again
  and the operator picks again. No version beyond the tip is deleted.
- D12: an opened copy (open without installing) is forgotten 15 minutes
  after it was opened. There is no route that closes it.
- D10: a manual send sends even while the vault space switch is off. The
  switch controls only the automatic sends. The state and a switch for the
  checkout are one row in the foot of the modal. The amendment of
  2026-12-15 below says when the row offers a manual send.

## Amendment 2026-12-14 — the main daemon sends for a peer with no connection

D6 keeps its rule: a daemon with its own connection uses it. A **peer** with
no connection of its own may now send its **cloud copies** through the
connection of its **main daemon**. Nothing else in this ADR changes.

- **Consent.** The peer's own vault space switch decides (ADR-0072 D8). The
  main daemon sends nothing for a peer whose switch is off.
- **Own connection first.** A peer with its own connection sends by itself,
  and the main daemon does not watch it.
- **One main daemon per peer.** A main daemon claims each peer for cloud
  sends, as for Telegram (ADR-0085 D14). A peer takes one claim at a time;
  a claim that is not renewed for 3 minutes ends, and another main daemon
  may take it. So a peer has one account and one history.
- **The trigger.** The cloud sender is one more watcher of the peer tree
  pollers (ADR-0052 §2, #1262). It holds the root folder of each peer
  checkout that has a vault, for as long as the peer's switch is on, and it
  goes on only when `.ralphy.vault` changed. It waits the same 60 s as D10,
  reads the encrypted bytes from the peer, and sends them. The label names
  the peer's host. The main daemon asks each peer which checkouts have a
  vault when it starts and again every few minutes.
- **The result goes back to the peer.** The peer records "sent as version
  X" or "failed", so its vault modal shows the state and the version stays
  the parent of the next send (D11).
- **Restore through the main daemon.** The Restore list is the main
  daemon's. Install into a peer checkout: the main daemon downloads the
  version and gives the bytes to the peer, which writes them with the same
  backup and the same check as a local install. Open stays on the main
  daemon; an entry restored into a peer checkout goes to the peer. Delete
  stays on the main daemon.
- **Settings → Cloud storage** shows the main daemon's connection and,
  below it, the peers that use it: each with its switch (written on the
  peer) and its state. A peer with its own connection shows that, with no
  switch. A peer that does not answer, or is too old, shows that.
- **Nobody sends.** While no main daemon holds the claim, the peer's vault
  modal says the change is pending. After 24 h of a pending change with no
  claim, the peer raises an attention request; the next send clears it.
- **Access (ADR-0072 D8).** The automatic calls (the claim, the state, the
  list of vaults, the encrypted bytes, the result) accept the daemon token.
  Install and a restored entry are relayed operator actions (ADR-0092 D10a).

## Amendment 2026-12-15 — Send now, and the first copy of a peer vault

- **Send now.** The Cloud storage row of the vault modal shows "Send now"
  while the switch of the checkout is on and the copy waits or was never
  sent. After a failed send it shows "Try again" instead. With a copy that
  is current, it shows no send button.
- **Send now on a peer checkout goes through the main daemon.** A peer with
  no connection of its own cannot send. So the main daemon that holds the
  peer's claim takes `vault.cloud.send` for that checkout: its cloud sender
  sends the vault at once, with no wait of 60 s, and the peer records the
  result as before. Then the main daemon asks the peer for `vault.state`,
  whose reply carries the new state. When it sent nothing, it relays the verb
  to the peer instead. A peer with its own connection sends by
  itself, as before. The main daemon sends nothing for a peer whose switch
  is off, and does not ask it for the bytes.
- **The first copy of a peer vault.** When the cloud sender first sees a
  vault that the peer lists with no send yet, it sends it after the wait of
  60 s, with no change needed. A vault already sent waits for a change, as
  before. A daemon with its own connection still sends after each capture;
  its first copy of an unchanged vault is a Send now.

# The vault keeps files that stay out of git in one age file in the checkout

Status: accepted
Kind: structural
Protects: recoverability, security

Amended 2026-12-10: D5, the identity is age's post-quantum hybrid identity and the scrypt work factor is fixed; the review of `age`, the module, the file layout and the access rule (D10) as the daemon can check it.

Amended 2026-12-10: D3 and D10, the ADE reaches the vault of a peer's checkout through its daemon, which relays each vault verb to the peer; the peer answers the operator only with a relay grant.

Amended by ADR-0103 (accepted, 2026-12-12): D2, the plain header carries the vault id; D3, a vault may move to another host by a restore from a cloud copy.

Amended 2026-12-11: D10a, the relay grant lasts like a local open vault: no time limit, kept owner-only on both hosts across a restart.

Amended 2026-12-15: D10, D11, D12 and D14, and new D17 and D18: vault profiles, `run` without `--secret`, `--dry-run`, `vault shell` and `--in`.

Amended 2026-12-15: D2 and D16, the vault leaves git; one vault per repo, shared by its worktrees; the daemon keeps the vault it last wrote.

Amended by ADR-0109 (proposed): D6, the identity of an open vault is a sealed secret of the store; the operator replaces it once per vault, and the vault header records it.

Amended 2026-12-25 (#1525): D5, D6 and D7, the header version 3 of a vault whose identity was replaced, and when it is replaced.

## Context

Some files of a project never go into git: a `.env`, a local config, a key
under `~/.ssh`. Some secrets of a project have no file at all: an API key,
the login of a service the project uses. When the disk is lost or the
checkout is cloned again, they are lost. The operator wants Ralphy to keep
them, protected by a password, in a file that is committed with the repo,
and wants agents to use them from the command line. For the secrets of a
project, this takes the place of a password manager such as Bitwarden.
Personal logins, browser autofill, mobile access and sharing with other
people stay out of scope.

The daemon already watches checkouts with OS events
(`crates/ralphy-daemon/src/watch.rs`), so it can see each change of such a
file. The repo's `.ralphy/` folder is gitignored and is read by the agents
that run in the checkout, so it can hold neither the vault nor its key. The
CLI reaches the daemon with the daemon token, which is stored owner-only
(`crates/ralphy-daemon/src/auth/token.rs`). The agent runs as the operator
and is not sandboxed (ADR-0072 D6). ADR-0072 D4 (write paths), D7 (secrets
Ralphy owns) and D8 (Ralphy never publishes on its own) apply to every rule
below.

## Decision

**D1. What the password protects.** The vault protects the copy that leaves
the host: the forge, a clone, a backup, a lost disk. It does not protect
against a process of the operator's own OS account on the host, and it does
not try to: such a process can already read the files and the daemon's
store. Another OS account on the same host can reach nothing of the vault.
The user docs state both limits.

**D2. One vault per checkout, in one file.** The **vault** is
`.ralphy.vault` at the root of the checkout. Ralphy writes it in the working
tree and never commits or pushes it: the operator commits it. When the vault
is created, the ADE offers to add `.ralphy.vault binary` to the
checkout's `.gitattributes`; the operator confirms, and Ralphy writes the
line in the working tree. The ADE warns when the line is missing.

**D3. A vault entry is a file on the daemon's host.** Its path is relative
to the checkout when the file is inside it, and absolute when it is outside.
Restore writes to that path or to another path on the same host. No rule
moves an entry to another machine. A checkout on a **peer** has its vault
kept by the peer's daemon. Reaching a peer's vault through the ADE is
not decided yet; no route does it today.

**D4. A vault secret is a named record with no file.** It holds one or more
fields that the operator names. A field is text (shown) or hidden (masked
until the operator reveals or copies it). There are no templates and no
TOTP fields: a second factor kept behind the same password stops being a
second factor.

**D5. The format is binary age, in two layers.** The vault holds its own age
X25519 identity, encrypted to the password with the age scrypt recipient at
age's default work factor. The body (entries, secrets, versions, paths,
names and dates) is encrypted to that identity. Only a header with the
format version is plain text. The identity's recipient never leaves the
daemon, so nobody outside the host can write a body the daemon opens. A
password has at least 15 characters and no composition rule. There is no
recovery key: a lost password loses the content.

**D6. The open vault's key lives in the daemon's store.** When the operator
gives the password, the daemon keeps the vault identity owner-only in the
daemon's store (`~/.ralphy`), by checkout, under ADR-0072 D7. It never
stores the password, and never writes the identity to the checkout or to the
repo's `.ralphy/`. A vault is open on a host while its identity is in that
host's store; a daemon restart does not close it.

**D7. Remembering the password does not close the vault.** Every 14 days
the ADE asks for the password as a memory check, as an item of the
attention list. A wrong answer warns the operator and offers a password
change; the vault stays open in both cases. A password change re-encrypts
only the identity. Earlier commits of the vault stay readable with the old
password; Ralphy offers no re-key and no rotation advice, and the user docs
say so.

**D8. Limits.** One entry is at most 2 MB; a bigger file keeps its last good
version and is marked as over the limit. The whole vault is at most 20 MB.
Each entry and each field keeps its current value and 10 earlier versions.
When a new version does not fit, the oldest earlier versions of the whole
vault are dropped until it fits, and the modal says how many. A current
value is never dropped: when the current values alone pass 20 MB, the write
fails, the entry is marked, and the attention list shows that the vault is
full.

**D9. Capture.** The daemon writes a new version when the content hash of a
watched entry changes, after a short debounce. A deleted or renamed file
keeps its entry, marked as missing. Changes made while the vault is closed or
the daemon is stopped are captured when it opens, by hash. Removing an entry
never touches the file on disk.

**D10. Who reaches the vault.** The operator's browser session reaches every
vault action. The CLI on the daemon's own host, with the daemon token,
reaches `list`, `show` (text fields only), `run`, `set` and `add`. Every
vault route refuses the console token, a peer token and the events token.
Removing a secret, a field or an entry, and restoring an entry, are done
only in the ADE. There is no MCP tool for the vault. The CLI never asks
for the password: on a host where the vault is not open, every vault command
fails and says to open the vault in the ADE.

**D11. An agent uses a hidden field only through `run`.**
`ralphy vault run --secret <name>… -- <command>` runs the command with the
fields of the named secrets in its environment. At least one `--secret` is
required. The variable name is `<SECRET>_<FIELD>` in upper case, with every
character that is not a letter or a digit replaced by `_`, unless the
operator set a name on the field. Two fields with one name fail the command
before it runs. A variable already in the environment is replaced, with a
warning on stderr that names it. The value of each hidden field is replaced
by `***` in the command's stdout and stderr. The masking stops an accident,
not an agent that encodes the value or writes it to a file. No command
prints a hidden value.

**D12. The CLI uses the vault of its checkout.** `run`, `show`, `set` and
`add` act on the vault of the checkout that holds the current directory.
There is no flag to name another checkout. `set` reads the value from stdin
only, never from an argument.

**D13. Every use is recorded.** Each `run` and `set` records the secret, the
program and its arguments (never the environment), the time and the origin
(a terminal, or the console and run when Ralphy knows them). The record
lives in the daemon's store, not in the vault, and the modal shows it.

**D14. No content leaves the vault in clear text except to the operator and
to a `run` command.** No event, log line, error or record of use carries the
value of an entry or of a hidden field; they carry only a path or a name and
a size.

**D15. Restore.** Restore shows its target and asks for confirmation; it
overwrites an existing file only after a second confirmation. It writes the
file owner-only (`0600`, or a protected DACL on Windows, by the routine of
ADR-0072 D7), and sets the execute bit only when the captured file had it.
A binary entry shows its size, hash and dates, with restore and download,
and no compare.

**D16. A merge conflict picks one whole vault.** When git reports
`.ralphy.vault` as unmerged, or it does not decrypt, the ADE asks the
operator to pick one side. There is no merge by entry. After the pick, the
daemon compares each entry with the file on this host by hash and captures a
new version where they differ. It keeps the other side owner-only in its
store, and the modal lists what only that side holds, with a copy into the
vault one item at a time, until the operator discards it. When the picked
side has another identity, the vault counts as closed on this host until the
operator gives the password; the old identity is then deleted.

## Consequences

- Each change of an entry or a secret rewrites the whole file, so every
  commit of the vault adds a new blob. D8 bounds this.
- The vault file is open to an offline password search, without limit and
  forever, including its old commits. Only scrypt and the password length
  (D5) stand against it; a hosted password manager can limit attempts, the
  vault cannot.
- A new outside dependency: the `age` crate. It is a vendored library under
  ADR-0072.
- The watcher now watches single files outside any checkout.
- The CLI gets a `vault` command group (D10–D12).
- The ADE gets a vault button in the FILES bar, a vault modal with a
  read-only Monaco view, and an "Add to vault" item in the tree menu. Each
  gets its entry in docs/DESIGN-SYSTEM.md first.

## Considered options

- **Our own format with Argon2id and XChaCha20-Poly1305.** Rejected: more
  code of our own to audit, for a format that must be read for as long as a
  repo keeps the file. age is specified and audited.
- **Armored (text) age.** Rejected: a merge writes conflict markers into the
  base64 and the file stops opening, and the file is a third bigger.
- **The key in the repo's `.ralphy/`.** Rejected: agents in the checkout
  read that folder by default, and it would travel with copies of the
  checkout.
- **Ralphy commits the vault on each change.** Rejected: it breaks
  ADR-0072 D8, and it would fill the history with one commit per save.
- **The reminder closes the vault.** Rejected: a closed vault stops
  capturing changes, which is the loss the vault exists to prevent.
- **`vault get` prints a hidden value for the agent.** Rejected: a value in
  the agent's context goes to the vendor and to the transcript.
- **A per-secret switch "agents may use".** Rejected: a process of the
  operator's account already reaches the host's data (D1), so the switch
  would add a step and protect nothing.
- **Approval of each use in the attention list.** Rejected: it stops
  unattended runs.
- **A re-key and a list of exposed secrets after a leaked password.**
  Rejected: the old commits stay readable whatever Ralphy does, and only the
  operator knows what to rotate at each service.
- **A password strength meter.** Rejected: a vendored library (zxcvbn) for
  little gain over the 15-character minimum.
- **An MCP tool.** Rejected: its result goes straight into the agent's
  context, and the CLI already reaches every vendor with a shell.

## Compliance

- D2: not checked by code: manual, reviewed in the PR (no git spawn in the
  vault module).
- D5: checked by a format test that decrypts a committed fixture vault, and
  a test that refuses a 14-character password (to be added with the first
  slice).
- D6: not checked by code: reviewed in the PR.
- D8: checked by a test that fills a vault past 20 MB and finds every
  current value (to be added with the slice of entries).
- D10: checked by a test that calls each vault route with the console,
  peer and events tokens and gets a refusal (to be added with the first
  slice); a new route is reviewed in the PR (as ADR-0072 D2).
- D11, D14: checked by a test that runs a helper child which prints its
  environment through `run`, and finds no hidden value in its output, in
  the logs or in the events (to be added with the slice of secrets).
- D15: checked by a test that restores an entry and reads its mode or DACL
  (to be added with the slice of restore).
- D16: not checked by code: reviewed in the PR.

## Amendment 2026-12-10 — the first slice: the library, the identity, the file and the access rule

Written by the first slice (#998), so that the record and the code agree.

**The review of `age`.** `age` 0.13.0 from crates.io, the library of the
`rage` project (github.com/str4d/rage), by Jack Grigg; the age format
itself is specified at c2sp.org/age. Licence MIT OR Apache-2.0, in the
allowlist of `deny.toml`. MSRV 1.87; the toolchain here is newer. Ralphy
takes it with no default features: no armor, no CLI code, no plugins, no
SSH keys and no `legacy` feature. It adds 81 new crates to `Cargo.lock`
and a second version of ten crates; ADR-0072 has the dated D12 exception
for them, with the list. The size of the binary was not measured.

**D5 changes: the identity is age's post-quantum hybrid identity.** The
vault holds an `age::pq::Identity` (ML-KEM-768 with X25519, written
`AGE-SECRET-KEY-PQ-1...`), not an X25519 identity. With no default
features, age 0.13 builds the X25519 identity only behind its `legacy`
feature, and calls it deprecated. The rest of D5 stays: the identity is
encrypted to the password with the scrypt recipient, the body is encrypted
to the identity, and only the header is plain text.

**D5 changes: the scrypt work factor is fixed.** The identity is locked at
work factor 18 (`N = 2^18`), and a vault opens when its work factor is 22
or less: the default and the limit of the reference age implementation.
age's own default measures the speed of the machine at that moment, so a
vault written on a fast machine could refuse to open on a slow or busy one.

**The file layout.** `.ralphy.vault` is, in this order:

1. the ASCII line `RALPHY-VAULT 1` and a line feed: the format version
   and nothing else;
2. a 4-byte big-endian length;
3. that many bytes: a binary age file to the password (one scrypt
   stanza) that holds the identity;
4. to the end of the file: a binary age file to the identity that holds
   the body, UTF-8 JSON of version 1 (`{"version": 1, "entries": [...],
   "secrets": [...]}`; every field has a default, and the last item of a
   list of versions or values is the current one).

The daemon rewrites the body with the identity from its store, without
the password. A password change rewrites only part 3.

**The module.** The vault code lives in the daemon,
`crates/ralphy-daemon/src/vault/`, not in `ralphy-core`: the daemon does
not import core (ADR-0032 §10), the fact index of docs/ARCHITECTURE.md
(§7) names the daemon that holds the checkout as the owner of the vault, and a crate of its own
would have one caller.

**D10, as the daemon can check it.** The daemon has one bearer secret, the
daemon token, and cannot tell the CLI from a peer's daemon that uses it.
So a vault verb sees one of two callers. The operator: a request with no
`Authorization` header that passed the guard (a browser session, or a
loopback request under the `Localhost` policy); the operator reaches every
vault verb. A bearer: a request with the daemon token (the CLI on the
host, or a peer's daemon); it reaches only `list`, `show`, `run`, `set`
and `add`. A verb that carries a password is also refused where the
request may not carry a secret (plain http that is not loopback, or a
forwarding header). A vault verb for a checkout of a peer is answered by
this daemon and not relayed. The console token does not exist yet; when
it does, it is a new kind of caller, refused. The events token never
reaches the daemon. This replaces the rule "every vault route refuses the
console token, a peer token and the events token", which the daemon
cannot check.

## Amendment 2026-12-10 — the vault of a peer's checkout, through the ADE

Decided by the operator on 2026-12-10. D3a to D10d replace the last
sentence of D3 ("Reaching a peer's vault through the ADE is not decided
yet; no route does it today.") and the sentence of the first amendment "A
vault verb for a checkout of a peer is answered by this daemon and not
relayed".

**D3a. The daemon the ADE talks to relays each vault verb to the peer.**
The main daemon sends a vault verb for a checkout of a peer to the peer's
`/api/peer/command`, as it sends the other one-reply verbs
(`relay_to_peer` in `routes/ws_command.rs`). The peer's daemon keeps the
vault and its key, and runs every verb. No vault content is kept on the
main daemon.

**D10a. A relay grant lets the peer answer the operator.** The main daemon
relays a vault verb only for the operator caller. A bearer (the CLI) never
reaches the vault of a peer: the CLI works on the checkout of its `cwd`
(D12). The peer answers a relayed verb as the operator only with a **relay
grant**:

- The peer makes a grant when a relayed `vault.open`, `vault.create` or
  `vault.check` gives the right password. It is a random token in the
  peer's reply. The main daemon keeps it, takes it out of the reply before
  the browser sees it, and sends it in a header with each later relay to
  that checkout.
- A grant is bound to one checkout. It has no time limit, and a restart
  of either daemon does not end it. It ends when the vault of its checkout
  gets a new password or a conflict pick, or reads as closed (its identity
  is gone or set aside). The main daemon drops the grants of a peer the
  operator removed at its next relayed vault verb.
- 2026-12-11: the grant lasts like a local open vault, so the operator
  types the password of a peer's vault once. Both hosts keep it in the key
  store, owner-only: the main daemon keeps the grant, and the peer keeps
  only the SHA-256 of each grant it made.
- Without a grant, a relay reaches only `vault.state`, `vault.create`,
  `vault.open` and `vault.check`. The state of an open vault then lists no
  entry. A grant the peer did not make, or a grant of another checkout,
  counts as no grant.

**D10b. Each hop checks the clear-text rule.** Every vault verb may cross.
The main daemon applies the access rule of the operator, with the
clear-text check, to the browser's request before it relays. The peer
applies `request_may_carry_a_secret` to the relayed request. The main
daemon dials a peer only on loopback, or on the local end of the ssh tunnel
of ADR-0067 (`classify_address` refuses every other address before a
socket opens), so the relay itself never crosses a network in clear text.

**D10c. The outside-files picker on a peer.** `dir.list` with `files` on a
peer lists files only for a repo with a live grant. The vault modal's
picker sends the project and its daemon, so the main daemon can send the
grant of that checkout.

**D10d. An older peer is named.** A peer that does not relay vault verbs
(it answers `vault-on-a-peer`, or `unknown verb`) is shown as an older
Ralphy with the advice to upgrade it. The peer protocol version stays 6:
an older peer's answer to a vault verb is a refusal, which the main daemon
turns into that advice, so no reply shape a page reads changes for it.

**A limit, measured from the code.** The body a peer may reply is capped
at 5,593,432 bytes (`MAX_PEER_BODY` in `peer/client.rs`). A restore that
asks before it replaces a file replies the file and the version as text,
each at most 2 MB: about 4.2 MB before JSON escapes. A text that JSON
escapes into more than the cap fails as a failed transport, and the restore
writes nothing.

Compliance:

- D10a: checked by tests of the peer route: without a grant a relay
  reaches only the four verbs; with a grant it reaches every verb; a forged
  grant and the grant of another checkout are refused.
- D10a (lifetime): checked by tests where a grant still holds after both
  grant stores are read again from disk, both files are owner-only, and a
  new password still ends the grant.
- D10b: checked by a test where a hidden-value verb is refused on a
  relayed request that may cross in clear text, and by a test with a fake
  peer where a reveal with no secret allowed never reaches the peer.
- D10a (the CLI): checked by a test with a fake peer where a bearer that
  names a peer's repo reaches nothing.
- D10d: checked by a test where a fake peer's `vault-on-a-peer` reply
  becomes the advice to upgrade.

## Amendment 2026-12-11 — the vault file in the FILES tree

D2 says the vault is `.ralphy.vault` at the root of the checkout. The FILES
tree now keeps that rule visible and keeps a second file from appearing:

- A click on `.ralphy.vault` at the root opens the vault modal of the
  checkout, never a tab. The row has a vault icon. A file of that name in a
  folder is an ordinary file.
- The byte-ops of the write path (`fswrite`: create, write, rename, copy,
  and the upload target) refuse a target whose name is `.ralphy.vault`, in
  any folder and in any spelling Windows opens as that name. They also refuse
  to rename, move or copy the root vault. A delete may remove it. Only the
  vault code writes the file.
- The tree's menu offers no Rename, Duplicate, Move or Add to vault on the
  vault file.

A shell, an agent or git can still create a file of that name; Ralphy reads
only the one at the root.

## Amendment 2026-12-12 — cloud copies (ADR-0103)

- D2: the plain header also carries the **vault id**, a random UUID made
  with the vault. The header becomes `RALPHY-VAULT 2`; a daemon still reads
  version 1 and adds the id at the next write (ADR-0103 D9).
- D3: "No rule moves an entry to another machine" now has one exception.
  The operator may restore a **cloud copy** of a vault into a checkout on
  any host (ADR-0103 D12). Nothing else moves a vault or an entry between
  hosts.

## Amendment 2026-12-15 — vault profiles, `vault shell` and `--in`

Decided by the operator on 2026-12-15 and built.

**Context.** The operator wants the secrets of a project as the environment
variables of the app they run (`npm run dev`, a test, a script), and wants to
see them with `echo` in a terminal. Today each command must name every
secret with `--secret`, and the ADE does not say what the *Variable* column
of a secret is for. Secret managers such as Doppler solve this with a `run`
command and a named set of secrets per environment: the variables exist
only in the process the command starts. This amendment takes that model.
It is not compatible with Doppler: no Doppler file or flag works here.

**D17. A vault profile is a named list of secrets.** A secret belongs to
zero or more **vault profiles**. The profile `dev` always exists. Any other
profile exists while at least one secret belongs to it; a profile has no
other content and no rename. The list is stored on the secret in the body
(`"profiles": ["dev", "prod"]`, default empty), so it is versioned with the
vault. Only the operator changes it, in the ADE: no CLI verb does. A secret
with no profile enters a command only when `--secret` names it. Two fields
that give one variable name in one profile are a collision: the ADE shows it
on the second secret, and a command with that profile fails before it runs.

In the ADE, the head of each secret shows its profiles as chips, or a
dashed "No profile" chip. A click opens a menu with one checkbox per
profile and an item to make a new one. A button in the head of the Secrets
tab opens a panel: pick a profile, copy the `ralphy vault run --profile …`
command, read the names of the variables it gives, and open a console that
starts in `vault shell` with that profile (D18). Each part gets its entry in
docs/DESIGN-SYSTEM.md first.

**D11 changes: `run` takes a profile.** The form is
`ralphy vault run [--profile <name>] [--secret <name>…] -- <command>`.

- With no `--profile` and no `--secret`, the command gets the secrets of
  the profile `dev`.
- With `--profile`, it gets the secrets of that profile. A profile that does
  not exist is an error, and the command does not start (decided by the
  operator on 2027-01-01): a wrong name must not start an app with no settings.
- With `--secret` and no `--profile`, it gets only the named secrets, as
  before. With both, it gets the profile and the named secrets.
- The sentence "At least one `--secret` is required" is removed. The rest
  of D11 stays: the variable names, the failure on two fields with one name,
  the warning when a variable of the environment is replaced, and the mask.

`--dry-run` runs nothing. It prints each variable the command would get,
the secret it comes from, and whether it replaces a variable of the
environment. It never prints a value, so it is not a use under D13.

**D12 changes: `--in <folder>` names another checkout.** `run`, `shell`,
`show`, `set`, `add` and `list` take `--in <folder>`. The folder is resolved
as the current directory is: to the registered project that holds it, whose
vault every worktree of the repo shares (D2a, in the next amendment). The
daemon refuses `--in` when the current directory is in an agent worktree,
so an agent keeps the vault of its own repo. Under D1 this stops an accident, not a process of the operator's
account, which can change its directory. The record of use (D13) carries
both folders.

**D18. `vault shell` opens a shell with a profile.**
`ralphy vault shell [--profile <name>] [--secret <name>…]` starts the
operator's shell on this host, the one a new ADE console starts, with the
variables that `run` would give, chosen by the same rules.

- The values are not masked: the operator reads them, for example with
  `echo`. D11's mask stays for `run`.
- The first line names the checkout, the profile and the variables, never a
  value. The shell also gets `RALPHY_VAULT=<repo>/<profile>`, which the
  operator may show in a prompt.
- The shell keeps the values it started with. A change in the vault reaches
  only a new shell. A change of directory does not change the vault.
- The command fails when its standard input is not a terminal, and says to
  use `run`. This stops the usual agent call, which runs a command with no
  terminal; it is not checked against an agent that makes one. Each agent
  adapter is measured before the slice is done.
- An agent started inside the shell inherits every variable. The user docs
  say so.
- Each `vault shell` is recorded as a use (D13), with the profile.

**D10 changes.** The CLI also reaches `shell`.

**D14 changes.** No content leaves the vault in clear text except to the
operator, to a `run` command, and to a `vault shell`.

**Consequences.**

- Secrets of staging or production kept in a vault on this host reach any
  agent that writes `--profile prod`. D1 holds: the vault does not protect
  against a process of the operator's account. The command line and the
  record of use show each such run.
- An older Ralphy reads a vault with profiles, because a field it does not
  know is ignored, and drops the profiles when it rewrites the vault. The
  body version stays 1. The operator marks the profiles again.
- The CLI gets `vault shell`, `--profile`, `--dry-run` and `--in`. The ADE
  gets the profile chips, the profile menu and the command panel.
- CONTEXT.md gets **Vault profile**. docs/vault.md changes with the slice.

**Considered options.**

- **Write the profile to the user's environment** (the registry on
  Windows, `~/.profile` or `launchctl setenv` elsewhere), and keep it
  updated. Rejected: the values sit in clear text outside the vault and stay
  after the vault closes or the daemon stops. A running process never gets a
  new value. Linux and macOS have no common place for it. Every console and
  every agent reads it, with no mask and no record.
- **`eval "$(ralphy vault env)"`** to load the current shell. Rejected: the
  command prints every value for the shell to read, against D11's "No
  command prints a hidden value". `vault shell` gives the same result without
  printing.
- **References such as `${OTHER}` inside a value.** Rejected: a value that
  holds `${` today, such as a generated password, changes meaning, so every
  value needs an escape rule. A reference to a removed secret has no good
  answer, and a field's versions no longer show its value.
- **Configs that inherit from a root, and one config per branch.** Rejected:
  profiles name the environments an app runs in, and a branch is not one.
  A flat list has no override rule to explain.
- **An "every run" set that a profile overrides.** Rejected after a mock:
  two ideas and one rule, where a list is one idea. A secret shared by every
  profile is checked in each one.
- **A file template that Ralphy fills and keeps updated** (`${NAME}` in a
  config file). Not decided. It is added when an app needs the values in a
  file and `run` and `vault shell` do not serve it.
- **Follow the directory, as direnv does.** Rejected: it needs a hook in
  each shell, on each OS.
- **A marker or color for a sensitive profile.** Rejected: one more idea for
  a warning the user docs give.

**Compliance.**

- D17: checked by a test that writes and reads a body with profiles, and a
  test where a bearer cannot change a profile.
- D11 (changed): checked by tests where `run` with no flag gives the
  secrets of `dev` only, a secret with no profile is absent, and a
  collision fails before the command runs.
- `--dry-run`: checked by a test that finds the variable names and no
  value in the output, and no record of use.
- D12 (changed): checked by a test where `--in` from an agent worktree is
  refused, and from a registered folder reaches the other checkout.
- D18: checked by a test where `vault shell` with a standard input that is
  not a terminal fails. The measurement of each agent adapter is written in
  the slice's PR.

## Amendment 2026-12-15 — the vault leaves git

Decided by the operator on 2026-12-15 and built.

**Context.** D2 keeps the vault in git so that a copy leaves the host. Cloud
copies (ADR-0103) now give that copy, and git costs the vault more than it
gives: a merge conflict picks a whole vault (D16), every old commit stays
open to an offline password search, each commit adds a blob, the file goes
to every fork, and the operator must remember to commit it. Git also gives
two things the cloud copy does not: a clone brings the vault, and an agent
worktree starts with the vault of its branch. The rules below replace both.

Measured with git 2.50.1 on Windows, 2026-12-15: a vault that one branch
still tracks and the working tree only excludes is replaced with no error
by `git switch` to that branch, and deleted by the switch back. Git treats
an ignored file as one it may overwrite.

**D2 changes: Ralphy keeps the vault out of git.** The vault stays
`.ralphy.vault` at the root of the registered checkout. When the daemon
creates or opens a vault that git does not ignore, it adds `/.ralphy.vault`
to the repo's `info/exclude`, the local excludes file that git shares across
worktrees and never commits (as `carry.rs` does for a share). No file of the
repo changes. The offer to write `.gitattributes`, and the warning when the
line is missing, are removed. The operator does not commit the vault.

**D2a. One vault per repo.** A vault verb from an agent worktree acts on the
vault of its registered checkout, and a relative entry path is relative to
that checkout. A `.ralphy.vault` in a worktree is an ordinary file, as in a
folder (amendment 2026-12-11). A vault entry or secret changed from a
worktree changes it for every worktree of the repo.

**D2b. A vault with no copy away from the host is named.** A vault that has
no cloud copy (the cloud space is off, the vault is excluded from it, or no
send has succeeded) raises an attention request: the vault exists only on
this computer. It ends when a send succeeds, or when the operator dismisses
it for that vault.

**D2c. The daemon keeps the vault it last wrote.** After each write, the
daemon keeps a copy of the vault file owner-only in its store. When the file
at the root differs from that copy, or is gone, and the daemon did not
change it, the daemon writes nothing to it and handles it as D16: the
operator picks the file at the root or the kept copy. A missing file is put
back from the kept copy after the operator confirms. This covers a branch
switch (measured above), a restore by another tool and a deletion.

**D2d. A vault that git tracks moves out once.** The vault modal of a vault
that git tracks offers "Remove from git". It removes the file from the index
(as `git rm --cached`) and adds the exclude line; the operator commits the
change (ADR-0072 D8). docs/vault.md says that earlier commits keep the vault
readable with its current password, and advises a password change (D7).
Ralphy does not rewrite history.

**D16 changes.** A merge no longer touches a vault that git does not track.
D16 stays for a vault git still tracks and for D2c.

**Consequences.**

- A clone on a new machine does not bring the vault. The operator restores
  the cloud copy (ADR-0103 D12).
- A branch has no vault of its own. Vault profiles name the environments
  (the profiles amendment above).
- An operator with no cloud storage keeps the vault on one host only, with
  the attention request of D2b.
- The offline password search reaches the cloud copies and the commits made
  before D2d, not each new change.
- The considered option "Ralphy commits the vault on each change" has no
  object any more.
- The **Vault** entry of CONTEXT.md ("the operator commits it") and
  docs/vault.md change with the slice.

**Considered options.**

- **Move the vault into the daemon's store**, with the registry linking the
  repo to the vault id. Rejected for now: it changes D2, D3, the FILES tree
  rule and every path, and gains little, because the file is encrypted.
- **A choice per vault: git, cloud or both.** Rejected: three states to
  explain and test, for no case at hand. It is added if a case needs git,
  such as a team that shares a vault through the repo.
- **Keep git as the default when no cloud storage is connected.** Rejected:
  two rules for one file. D2b names the risk instead.
- **Write `.ralphy.vault` to the repo's `.gitignore`.** Rejected: it
  changes a file of the project in every clone, and the operator commits it.

**Compliance.**

- D2: checked by a test where creating a vault adds the exclude line once,
  and a second open adds nothing.
- D2a: checked by a test where a vault verb from an agent worktree reads
  and writes the vault of the registered checkout.
- D2b: checked by a test where a vault with the cloud space off raises the
  attention request, and a successful send ends it.
- D2c: checked by a test where the file at the root is replaced and then
  deleted from outside the daemon, and the daemon writes nothing until the
  operator picks.
- D2d: not checked by code: reviewed in the PR.

## Amendment 2026-12-25 — header version 3, a vault whose identity was replaced (#1525)

ADR-0109 D6 replaces the identity of a vault once, because a store or a
backup from before the first sealing holds it in clear. This amendment says
how.

- **D5: the header becomes `RALPHY-VAULT 3 <vault id>`** when the identity is
  replaced. The rest of the file has the layout of version 2, and the vault
  id does not change. A body write and a password change keep the version. A
  daemon reads versions 1, 2 and 3. A new vault has version 2, as before.
- **D7: a typed password replaces the identity**: opening the vault, a right
  answer to the password check, and a password change. The daemon makes a new
  identity, locks it with that password and seals the body to it. Only a
  vault of version 1 or 2 gets a new identity. A password change of a
  version 3 vault encrypts only the identity again, as D7 says.
- **D6: the order of the writes.** The old identity is set aside in the
  store, the new one is kept, the vault file is written, it is opened again
  with the password, and then the old identity is deleted. When the daemon
  stops in between, one of the two identities opens the vault, and the next
  read keeps that one. A stop after the vault file is written and before its
  copy in the store leaves the vault as changed (D2c): the operator picks a
  side, and each side opens. A write that fails puts the old identity back.
- **A vault keeps its identity** while git reports it as unmerged, while it
  differs from the copy the daemon last wrote (D2c), and in a store that has
  no store key, where the new identity would lie in clear too. The next typed
  password tries again.
- **D10a: the relay grants of the vault end** with its old identity.
- **D16: the kept other side** of a conflict is sealed again to the new
  identity, so its items can still be copied.

**Consequences.**

- An older Ralphy does not open a version 3 vault: it says that the file is
  not a vault that it can read. Every host of the vault needs the update.
- A second host that has the vault open with the old identity reads it as
  closed when the new file arrives. The password opens it, and that host
  takes the new identity and replaces nothing.
- Two hosts that replace the identity of their own copy at the same time make
  two versions of the vault. The operator picks one, as for any two versions.
- Earlier commits and cloud copies stay readable with the old identity
  (ADR-0109 D6).

**Considered options.**

- **A field in the encrypted body.** Rejected: an older Ralphy drops it when
  it writes the vault, and the identity would be replaced again.
- **Version 3 for a new vault.** Rejected: the version would no longer say
  that the identity was replaced, and an older Ralphy could not open a vault
  from its first day.

**Compliance.** The tests of `crates/ralphy-daemon/src/vault/tests/`:

- D5: `every_header_version_opens`.
- D7: `a_typed_password_replaces_the_identity` (the grants of D10a too) and
  `a_replaced_identity_is_not_replaced_again`.
- D6: `a_stopped_replacement_still_opens` (each side of a stop between the
  vault file and its copy opens too), `the_old_identity_is_set_aside_before_the_new_one_is_kept`
  and `the_old_identity_stays_set_aside_when_the_new_file_does_not_open`.
- The cases that keep the identity:
  `a_vault_in_conflict_keeps_its_identity_until_the_conflict_ends` (D16 too),
  `a_store_that_seals_nothing_keeps_the_identity` and
  `a_vault_whose_copy_is_not_kept_keeps_its_identity`.
- The second host: `a_second_host_takes_the_new_identity`.

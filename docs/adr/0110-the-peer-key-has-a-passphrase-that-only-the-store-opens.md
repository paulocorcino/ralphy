# The peer key has a passphrase that only the store opens

Status: proposed
Kind: structural
Protects: security

Amends ADR-0067 §3 (Ralphy stores one passphrase: the one it makes for the
**peer key**, as a **sealed secret**) and its amendment of 2026-09-30, P1
(the askpass socket also answers the passphrase of the peer key, for the
daemon as well as the CLI); ADR-0109 D2 and D8 (the peer key leaves the list
of files that are not sealed; its passphrase joins the sealed secrets).

## Context

The peer key (`~/.ralphy/ssh/peer_ed25519`, ADR-0067 §3) has no passphrase
(`crates/ralphy-cli/src/host.rs:342`, `ssh-keygen -N ""`). One key signs in
to every peer on another machine. ADR-0109 seals the other secrets of the
store, but leaves this file owner-only, because `ssh` reads it itself
(ADR-0109 D2). So a copy of the store still reaches every peer on another
machine, and on each of them the attacker is a process of the operator's
account, which opens every sealed secret of that host (ADR-0109 D8).

Every `ssh` that uses the key runs with `BatchMode=yes`: the tunnel
(`crates/ralphy-daemon/src/peer/tunnel.rs:78`) and the commands of the host
flows (`crates/ralphy-cli/src/host/ssh.rs:63`). The tunnel passes the key
with `-i` and no `IdentitiesOnly`. The descriptor of a peer keeps the
absolute path of the key (`crates/ralphy-daemon/src/peer.rs:75`). Only the
CLI runs `ssh-keygen` (`crates/ralphy-cli/src/host.rs:306-347`). The
password sign-in of ADR-0067 already runs `ssh` without `BatchMode`, with
the `ralphy` binary as `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force`; that
child `ralphy` gets the password over a loopback socket guarded by a
one-time nonce, from the process that started `ssh`. The socket server is
scoped to a CLI flow that waits for its `ssh`
(`crates/ralphy-cli/src/host/password.rs:110-139`); the tunnel is started
detached and nobody waits for it (`tunnel.rs:137-153`).

Measured on 2026-12-24
([docs/research/peer-key-spike-2026-12-24.md](../research/peer-key-spike-2026-12-24.md)),
on `OpenSSH_for_Windows_9.5p2`, `OpenSSH_8.9p1` (Ubuntu 22.04 on WSL) and
`OpenSSH_8.6p1` (macOS 12.7.6), with stdin closed and no terminal:

- with `BatchMode=yes`, `ssh` never asks for a passphrase, and a key that
  has one is refused;
- with `BatchMode=no`, `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force`, `ssh`
  calls the helper once, with the prompt
  `Enter passphrase for key '<path>':`, and signs in; on Windows also from a
  process with no console. A wrong passphrase costs one attempt with
  `NumberOfPasswordPrompts=1`;
- `ssh-keygen` takes a new passphrase through the same helper, with two
  prompts each time: "Enter passphrase (empty for no passphrase):" and
  "Enter same passphrase again:" to generate a key, "Enter new passphrase
  (empty for no passphrase):" and "Enter same passphrase again:" to add a
  passphrase to a key, whose public half does not change (Windows and WSL);
- a private `ssh-agent` works on Linux and macOS, but the OpenSSH agent of
  Windows does not run as a private process without elevation; a key on a
  file descriptor or on stdin is refused.

## Decision

**D1. The peer key is encrypted with a passphrase that is a sealed
secret.** The key file is an OpenSSH private key encrypted with a
passphrase: 32 random bytes, encoded as base64url. The passphrase is a
variant of the closed list of ADR-0109 D2. The operator never sees or types
it. A copy of the store then opens no peer as far as the **protection
level** of the daemon holds (ADR-0109 D7 and D8); at the owner-only level it
protects nothing.

**D2. The key and its passphrase are one generation, switched atomically.**
The key, its public half and its sealed passphrase carry the same
generation id in their file names. One small pointer file of the store,
replaced by an atomic rename, names the current generation. A generation
that the pointer does not name is never used, and is deleted only after
nothing needs it. No step writes a key file in place: `ssh-keygen -p` runs
on an owner-only copy, and the copy becomes a new generation. The
passphrase follows "open or mint" (ADR-0109 D5): it is written before its
key is generated, and an existing passphrase is never replaced.

**D3. `peer::key` owns the key; a peer uses the key by a mark, not by a
path.** The module `ralphy-daemon::peer::key` finds `ssh-keygen`, generates
a key, adds a passphrase to an old key, tells whether a key has a
passphrase, and builds the path of the current generation. The CLI and the
first sealing call it; no other code runs `ssh-keygen` to make or change the
peer key. A descriptor records that its tunnel uses the peer key, in place
of the absolute path it keeps today; the daemon builds the path of the
current generation when it starts `ssh`. A descriptor that names another
identity file keeps it as it is.

**D4. `ssh` and `ssh-keygen` get the passphrase through the askpass path
that exists, moved into one module.** The module
`ralphy-daemon::peer::askpass` holds the whole protocol: the environment
(`RALPHY_ASKPASS`), the child side that `main` dispatches to, the server,
and the rule of each kind of secret. The `ralphy` binary is `SSH_ASKPASS`,
found with `running_exe()` (a long-lived daemon on Linux can outlive the
file it started from), with `SSH_ASKPASS_REQUIRE=force` and the `DISPLAY`
placeholder that the password sign-in already sets for an OpenSSH older
than 8.4. The process that holds the secret answers the child `ralphy`; the
child never opens the store, so no new kind of process opens the **store
key** (ADR-0109 D9).

- Each request names a nonce. A registry maps each nonce to a kind of
  secret, its rule, the answers it has left and a deadline. A nonce whose
  answers are spent or whose deadline passed answers nothing.
- The rules are exact lists of prompts, with a count for each:

  | Kind | Prompts answered | Answers |
  | --- | --- | --- |
  | `ssh` with the peer key | `Enter passphrase for key '<path>':`, where `<path>` is the path that D3 built for this `ssh` | 1 |
  | `ssh-keygen` generating a key | `Enter passphrase (empty for no passphrase):`, then `Enter same passphrase again:` | 2 |
  | `ssh-keygen` of OpenSSH 10 generating a key (measured 2026-12-25) | `Enter passphrase for "<path>" (empty for no passphrase):`, then `Enter same passphrase again:` | 2 |
  | `ssh-keygen -p` on a key with no passphrase | `Enter new passphrase (empty for no passphrase):`, then `Enter same passphrase again:` | 2 |
  | Account password | the rules of ADR-0067 P3 | 1 |

  OpenSSH 8.9, 9.5 and 10.0 cut the path in the prompt of `ssh` after 100
  bytes (measured 2026-12-25). A cut path can name more than one file, so it
  gets no answer, and the tunnel says to use a shorter path for the store.

  Any other prompt gets no answer. `Enter old passphrase:` means the key
  already has one; the flow stops and does not change the key.
- In the daemon, one listener lives as long as the daemon, and each
  connection is read on its own thread with a short time limit to receive
  its nonce, so an idle connection from another local account delays no
  other request. The tunnel registers its nonce before it starts `ssh`,
  without holding the tunnel lock, with a deadline that covers the
  connection and the key exchange (60 seconds). A reconnect is a new `ssh`
  with a new nonce. The CLI keeps a server scoped to its flow, from the same
  module.
- The daemon opens the passphrase with the other sealed secrets, when it
  opens the store key at start (ADR-0109 D4), and keeps it in memory. A
  reconnect does not depend on the store. When the store key does not open
  at start, every tunnel that uses the peer key stays down, and the ADE
  says why, as ADR-0109 D5 says for every sealed secret.

**D5. An `ssh` that uses the peer key runs without `BatchMode`, and with the
options that keep every other prompt away.** One function of the askpass
module adds them, and both the tunnel argv and the argv of the host flows
call it: `BatchMode=no`, `PreferredAuthentications=publickey`,
`NumberOfPasswordPrompts=1`, `IdentitiesOnly=yes`, and the
`StrictHostKeyChecking=yes` they already have, with stdin closed.
`IdentitiesOnly=yes` is new on the tunnel: a tunnel that names the peer key
no longer also tries the keys of the operator's agent. An `ssh` that signs
in with the operator's own config or agent, with no peer key, keeps
`BatchMode=yes` and its options. The reasons that a tunnel ended learn the
words of a refused passphrase.

**D6. The first sealing adds a passphrase to the old key; then the daemon
replaces the key, with no action from the operator.** This follows ADR-0109
D6: no step asks the operator for anything, and no step adds a screen or an
attention item.

- At the first sealing, the daemon asks `peer::key` whether the key has a
  passphrase. If it has none, `ssh-keygen -p` makes a first generation with
  a passphrase, from a copy (D2). The public half does not change, so every
  host keeps signing in and nobody adds a host again.
- A copy of the old file, made before, still signs in to every host. So the
  daemon then replaces the key in the background. It runs the host flow of
  the CLI that does it, as it runs the other host flows (ADR-0067 §11). A
  record of the store keeps its state: the new generation, and for each
  host whether the new line was added and whether the old line was
  removed. The record makes each step resumable and is also the lock: a
  second replacement does not start while one runs, and a host added while
  it runs gets the lines of both generations.
  1. make a new generation, next to the current one;
  2. on each host, sign in with the current key, append the new public
     line, and check a sign-in with the new key;
  3. when every host has the new line, point the pointer file at the new
     generation; from then on the tunnels use it;
  4. on each host, remove the old line, with the remove step of ADR-0067
     §9, which deletes a line by its key body.
- A host that does not answer is tried again each time its tunnel comes
  up. Step 3 waits for every host the daemon knows; a host that the
  operator removes leaves the wait. In step 4 the old line stays on a host
  until it answers. The old generation is deleted after step 3; the record
  keeps only its public body.
- The record keeps the public body of each old generation until every host
  that may hold it has had its old line removed. This includes a host that
  `ralphy host remove` forgot while it did not answer (ADR-0067 §9): its
  name and the body stay in the record, and the old line is removed if the
  host is added again.
- `ralphy doctor` names the hosts that the replacement still waits for, and
  the forgotten hosts that may still hold an old line. The ADE shows
  nothing while the replacement waits.

**D7. What this does not stop.** A process of the operator's account can
ask the daemon to open a tunnel, or open the store, as ADR-0109 D8 says. A
running `ssh` holds the open key in its memory for the life of the tunnel.
A host where the operator's own key signs in is not changed: that key is
the operator's.

- A host behind a `ProxyJump` or a `ProxyCommand` in the operator's SSH
  config: the `ssh` of the jump inherits the askpass environment, but not
  the options of D5. A hostile jump host could show the prompt of the peer
  key and receive the passphrase, which opens the key only together with a
  copy of the key file. Each `ssh` gets one answer, so a jump that spends
  it makes the tunnel fail where the operator sees it.
- An OpenSSH older than 8.4 as the client relies on the `DISPLAY` rule,
  measured on 8.9 with no `SSH_ASKPASS_REQUIRE`, not on 8.2 itself; it is
  checked by hand before the first release with this change.

## Consequences

- ADR-0067 §3 changes: "Ralphy never stores a password or a key
  passphrase" becomes "Ralphy never stores a password; it stores one key
  passphrase, the one it makes for the peer key, as a sealed secret". Of the
  reasons §3 gives against a stored secret, the three keyring back ends and
  the macOS prompt after each update are answered by the store key of
  ADR-0109. One remains: a host where the store key does not open (D4) has
  no tunnel that uses the peer key until the cause is fixed.
- ADR-0067 P1 changes: the daemon also runs the askpass path, for every
  tunnel that uses the peer key, and the server leaves `ralphy-cli` for the
  askpass module.
- ADR-0109 D2 changes: the peer key leaves the files that are not sealed,
  and "peer key passphrase" is one more sealed secret. ADR-0109 D8 no longer
  says that the peer key opens from any copy.
- The public API of `ralphy-daemon` grows by the two modules: in
  `peer::askpass` the environment name, the child entry, the server and its
  registry, and the function of the options of D5; in `peer::key` the
  generation, the `ssh-keygen` calls and the path of the current generation.
  The CLI stops exporting its own `keygen` and `serve`.
- The descriptor format changes from a path to a mark for the peer key (D3).
- An older Ralphy cannot use an encrypted peer key, as it cannot read any
  sealed secret (ADR-0109). After a rollback to an older version, every
  tunnel that uses the peer key stays down until Ralphy is updated again or
  each host is added again.
- Each tunnel start runs one more child `ralphy` and one socket answer.
- docs/ARCHITECTURE.md lists `ssh-keygen` and its owner in §6, the
  replacement of the peer key in §7, and the askpass socket in §9.
- The code and the text a user reads that say the peer key has no
  passphrase change with the implementation: `peer/key.rs` (its module
  comment), `host.rs` (the comment of `keygen`), `host/ssh.rs` (the
  comment of `ssh_argv`) and the message of `pair/connect.rs` that says
  Ralphy does not use a key with a passphrase.
- Tests: the answer rules, the registry, the argv and the replacement steps
  are unit tests. `ssh` and `ssh-keygen` are faked by a Rust helper binary
  (docs/TESTING.md). A real sign-in with an encrypted key is checked by hand
  on each platform before the release.

## Considered options

- **Leave the key with no passphrase** (the limit of ADR-0109 D8). A copy
  of the store reaches every peer on another machine, and from there every
  sealed secret of each.
- **A private agent that holds the key in memory.** It keeps the key off
  the disk on Linux and macOS, but the OpenSSH agent of Windows needs
  elevation; Ralphy would have to serve the agent protocol on a named pipe,
  a new protocol to own, when the askpass path already exists.
- **The key on a file descriptor or on stdin.** Measured: `ssh` refuses it.
- **The child `ralphy` opens the sealed passphrase itself.** One more kind
  of process would open the store key (ADR-0109 D9), and it would run with
  the environment `ssh` gives it. The socket keeps the secret in the
  process that already holds it.
- **Generate and encrypt the key in Rust**, for example with the `ssh-key`
  crate. A new cryptographic dependency to review (ADR-0072 D12), when
  `ssh-keygen` is already required by the host flows and takes the
  passphrase through askpass.
- **One socket per tunnel start, as the CLI flow has.** A detached tunnel
  has no flow that waits for it, and every reconnect would start a thread
  that polls.
- **Rename the key and the passphrase file in place, with no generation.**
  A crash between the two renames leaves a key with the passphrase of
  another, and every tunnel fails.
- **Build the jump of a `ProxyJump` in Ralphy, with `BatchMode=yes` on the
  jump.** It closes the gap of D7 for a `ProxyJump`, not for a
  `ProxyCommand`, which can run any program; more code for an attack that
  needs a hostile jump host and a copy of the key file at once. The
  operator chose to state the limit.
- **Encrypt the old key and never replace it.** A copy made before the
  first sealing would sign in to every host for good.
- **Replace the key at the first sealing, with no action.** A host that
  does not answer at that moment would lose its access, and the operator
  could not reach it to add the new line.

## Compliance

- D1: not checked by code yet: a planned test, on the platform suites, that
  a generated peer key does not open with an empty passphrase.
- D2: not checked by code yet: planned unit tests that a crash at each step
  of a new generation leaves the pointer on a generation whose key and
  passphrase match, and that an existing passphrase is never replaced.
- D3: not checked by code yet: a planned ratchet that no code outside
  `peer::key` runs `ssh-keygen` with `-t`, `-p` or `-f` on the peer key.
- D4: not checked by code yet: planned unit tests of each rule (the exact
  prompts, the counts, `Enter old passphrase:` refused) and of the registry
  (a spent or late nonce answers nothing, an idle connection does not block
  another).
- D5: not checked by code yet: planned unit tests that the tunnel argv and
  the host-flow argv carry the options of D5 with the peer key, and keep
  `BatchMode=yes` without it; a test with a fake `ssh-keygen` that no argv
  has `-N` or `-P` with a value.
- D6: not checked by code yet: a planned test of the replacement with a
  fake host shell: the new line is on every host before the pointer moves,
  a stop at any step resumes from the record, a host that does not answer
  or was forgotten stays in the record with its old body, and a host added
  during the replacement gets both lines.
- D7: not checked by code: a limit stated for the docs.

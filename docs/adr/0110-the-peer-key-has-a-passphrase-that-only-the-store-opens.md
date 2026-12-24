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
(`crates/ralphy-cli/src/host.rs:334`, `ssh-keygen -N ""`). One key signs in
to every peer on another machine. ADR-0109 seals the other secrets of the
store, but leaves this file owner-only, because `ssh` reads it itself
(ADR-0109 D2). So a copy of the store still reaches every peer on another
machine, and on each of them the attacker is a process of the operator's
account, which opens every sealed secret of that host (ADR-0109 D8).

Every `ssh` that uses the key runs with `BatchMode=yes`: the tunnel
(`crates/ralphy-daemon/src/peer/tunnel.rs:78`) and the commands of the host
flows (`crates/ralphy-cli/src/host/ssh.rs:63`). The password sign-in of
ADR-0067 already runs `ssh` without `BatchMode`, with the `ralphy` binary as
`SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force`; that child `ralphy` gets the
password over a loopback socket guarded by a one-time nonce, from the process
that started `ssh` (`crates/ralphy-cli/src/host/password.rs`).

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
- `ssh-keygen` takes a new passphrase through the same helper, both to
  generate a key and to add a passphrase to an existing key, whose public
  half does not change (Windows and WSL);
- a private `ssh-agent` works on Linux and macOS, but the OpenSSH agent of
  Windows does not run as a private process without elevation; a key on a
  file descriptor or on stdin is refused.

## Decision

**D1. The peer key is encrypted with a passphrase that is a sealed
secret.** The key file is an OpenSSH private key encrypted with a
passphrase: 32 random bytes, encoded as base64url. The passphrase is a
variant of the closed list of ADR-0109 D2, in its own sealed file next to
the key. The operator never sees or types it. A copy of the store without
the **store key** opens no peer.

**D2. `ssh` gets the passphrase through the askpass path that exists.** The
`ralphy` binary is `SSH_ASKPASS`, with `SSH_ASKPASS_REQUIRE=force` and the
`DISPLAY` placeholder that the password sign-in already sets for an OpenSSH
older than 8.4. The process that starts `ssh` opens the sealed passphrase
and answers the child `ralphy` over a loopback socket with a one-time
nonce, as the password sign-in does. The child `ralphy` never opens the
store itself, so no new kind of process opens the store key (ADR-0109 D9).

- The socket server moves from `ralphy-cli` to the peer module of
  `ralphy-daemon`, so the tunnel of the daemon and the host flows of the
  CLI use one implementation. The child side does not change.
- Each kind of secret has its own rule for which prompt it answers. The
  passphrase answers only the prompt that names the path of the peer key,
  once per `ssh` process. The password keeps the rules of ADR-0067 P3.
- For a tunnel, the socket lives until it has answered once or the
  connection attempt has timed out. A reconnect is a new `ssh`, with a new
  socket and a new nonce.

**D3. An `ssh` that uses the peer key runs without `BatchMode`, and with the
options that keep every other prompt away.** One function adds them, and
both the tunnel argv and the argv of the host flows call it:
`BatchMode=no`, `PreferredAuthentications=publickey`,
`NumberOfPasswordPrompts=1`, `IdentitiesOnly=yes`, and the
`StrictHostKeyChecking=yes` they already have, with stdin closed. An `ssh`
that signs in with the operator's own config or agent, with no peer key,
keeps `BatchMode=yes`.

**D4. The passphrase never goes in an argv.** `ssh-keygen` generates the
peer key, and adds a passphrase to an old one, with the passphrase given
through the askpass path of D2: never `-N` or `-P` with a value. The sealed
passphrase is written before the key is generated. A crash between the two
leaves a passphrase with no key, and the next attempt generates the key;
it never leaves a key with no passphrase.

**D5. The first sealing encrypts the old key; then the operator replaces
it.** This follows ADR-0109 D6.

- At the first sealing, the daemon adds a passphrase to the existing peer
  key (`ssh-keygen -p`). Its public half does not change, so every host
  keeps signing in and nobody adds a host again.
- A copy of the old file, made before, still signs in to every host. So the
  ADE then shows an attention item to replace the peer key. It runs as a
  host flow of the CLI, as the others do (ADR-0067 §11):
  1. generate a new key with a new passphrase, next to the old one;
  2. on each host, sign in with the old key, append the new public line,
     and check a sign-in with the new key;
  3. when every host has the new line, put the new key in place of the old
     one; from then on the tunnels use the new key;
  4. on each host, remove the old line, with the remove step of ADR-0067
     §9, which deletes a line by its key body; then delete the old key.
- A host that does not answer keeps the item open, and the item names it.
  In step 2 the operator may go on without that host and add it again
  later. In step 4 the old line stays on that host until it answers.

**D6. What this does not stop.** A process of the operator's account can
ask the daemon to open a tunnel, or open the store, as ADR-0109 D8 says. A
running `ssh` holds the open key in its memory for the life of the tunnel.
A host where the operator's own key signs in is not changed: that key is
the operator's. An OpenSSH older than 8.4 as the client relies on the
`DISPLAY` rule, measured on 8.9 with no `SSH_ASKPASS_REQUIRE`, not on 8.2
itself; it is checked by hand before the first release with this change.

## Consequences

- ADR-0067 §3 changes: "Ralphy never stores a password or a key
  passphrase" becomes "Ralphy never stores a password; it stores one key
  passphrase, the one it makes for the peer key, as a sealed secret". The
  reasons §3 gives against a stored secret (three keyring back ends, a
  headless Linux host, a prompt after each macOS update) do not apply to
  the store key of ADR-0109.
- ADR-0067 P1 changes: the daemon also starts `ssh` with the askpass path,
  for every tunnel that uses the peer key.
- ADR-0109 D2 changes: the peer key leaves the files that are not sealed,
  and "peer key passphrase" is one more sealed secret. ADR-0109 D8 no longer
  says that the peer key opens from any copy.
- Each tunnel start runs one more child `ralphy` and one socket answer.
- An older Ralphy cannot use an encrypted peer key, as it cannot read any
  sealed secret (ADR-0109).
- Tests: the answer rules and the argv are unit tests. `ssh` and
  `ssh-keygen` are faked by a Rust helper binary (docs/TESTING.md). A real
  sign-in with an encrypted key is checked by hand on each platform before
  the release.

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
- **Encrypt the old key and never replace it.** A copy made before the
  first sealing would sign in to every host for good.
- **Replace the key at the first sealing, with no action.** A host that
  does not answer at that moment would lose its access, and the operator
  could not reach it to add the new line.

## Compliance

- D1: not checked by code yet: a planned test that a generated peer key
  does not open with an empty passphrase (`ssh-keygen -y -P ""` refused),
  on the platform suites.
- D2: not checked by code yet: planned unit tests of the answer rule: it
  answers the prompt of the peer key once, and refuses another key path, a
  password prompt and a second request.
- D3: not checked by code yet: planned unit tests that the tunnel argv and
  the host-flow argv carry the options of D3 with a peer key, and keep
  `BatchMode=yes` without one.
- D4: not checked by code yet: a planned test, with a fake `ssh-keygen`,
  that no argv has `-N` or `-P` with a value, and that the sealed
  passphrase exists before the key.
- D5: not checked by code yet: a planned test of the replacement with a
  fake host shell: the new line is added on every host before any old line
  is removed, a host that does not answer stays in the item, and the old
  key is deleted last.
- D6: not checked by code: a limit stated for the docs.

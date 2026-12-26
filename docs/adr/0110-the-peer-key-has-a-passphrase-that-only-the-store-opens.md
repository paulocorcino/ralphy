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
  | `ssh-keygen -y` that opens a key (measured 2026-12-25) | `Enter passphrase:` (OpenSSH 8.2, 8.9 and 9.5), or `Enter passphrase for "<path>":` (10.0) | 1 |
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
- A listener reads at most 32 requests at a time. It closes one more with no
  answer, so another local account cannot make it start threads without end.
- An `ssh` or `ssh-keygen` that asks Ralphy starts, on Linux and macOS, in a
  new session, so it has no controlling terminal. An OpenSSH older than 8.4
  ignores `SSH_ASKPASS_REQUIRE` and asks the terminal when there is one
  (measured 2026-12-25 on 8.2 and 8.9). This covers the peer key and the
  password sign-in. An `ssh` that signs in with the operator's own key stays
  in the session of the terminal. Ctrl+C does not reach the new session, so
  `ralphy host` ends it when a stop signal ends `ralphy host` itself. A
  `SIGKILL` of `ralphy host` cannot do that: its `ssh` then runs until its
  pipes close, and a tunnel that was only being tested can stay open.
- The daemon opens the passphrase with the other sealed secrets, when it
  opens the store key at start (ADR-0109 D4), and keeps it in memory. A
  reconnect does not depend on the store. When the store key does not open
  at start, every tunnel that uses the peer key stays down, and the ADE
  says why, as ADR-0109 D5 says for every sealed secret.

**D5. An `ssh` that uses the peer key runs without `BatchMode`, and with the
options that keep every other prompt away.** One function of the askpass
module adds them, and both the tunnel argv and the argv of the host flows
call it: `BatchMode=no`, `PreferredAuthentications=publickey`,
`NumberOfPasswordPrompts=1`, `IdentitiesOnly=yes`, `AddKeysToAgent=no`, and
the `StrictHostKeyChecking=yes` they already have, with stdin closed.
`AddKeysToAgent=no` keeps the open key out of the operator's agent, also when
the operator's SSH config asks for it. On macOS, when the program is
`/usr/bin/ssh`, the function adds `UseKeychain=no`: with `UseKeychain yes` in
the config, the `ssh` of Apple keeps the passphrase in the login keychain. Only
that `ssh` knows the option, and another one ends on it. `IgnoreUnknown` is not
used, because it would replace the value of the operator.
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
- The old key is deleted only after `ssh-keygen -y` opened the new file with
  the passphrase. A new key of `ralphy host add` gets the same proof before the
  pointer names it.
- The daemon does not answer while its start waits for `ssh-keygen`, and
  `ralphy daemon restart` waits 10 seconds for an answer. So all the runs of one
  start together have 5 seconds, and the start waits at most 3 seconds for the
  lock of the key. After that the old key stays in use, and the next start tries
  again.
- A key file whose path `ssh` cuts in its prompt (D4) gets no passphrase: the
  old key stays as it is, and `ralphy host add` makes no key there.
- A key with no `.pub` file is encrypted too: the public half is in clear in
  the key file.
- A step that fails is in the list of what the first sealing did not do, and
  `ralphy doctor` says that the key has no passphrase, and why. It also
  names an old key file that stays beside the key in use.
- A generation that the pointer does not name is deleted at the next start.
  When the key in use has no file (the pointer is lost, or it is an old one
  from a backup), nothing is deleted: one of the generations can be the only
  key. The log then names the pointer file, and Ralphy does not guess a
  pointer.
- Lock order: first the lock of the key (`ssh/peer-key.lock`), then the lock
  of the store. `ralphy host add` holds the first one while it seals the
  passphrase.
- A copy of the old file, made before, still signs in to every host. So the
  daemon then replaces the key in the background. The first sealing saves the
  record of the replacement before the pointer names the first generation, so a
  stop loses nothing. When this record cannot be saved, the old key stays in use.
- The daemon runs the host flow of the CLI that does it, `ralphy host
  replace-key`, as it runs the other host flows (ADR-0067 §11): once after its
  start, and once each time the tunnel of a host that waits comes up, one run at
  a time and with no timer. It runs it only when the record exists, and with
  `--continue`, because with no record the command starts another replacement.
  The page has no verb for it. A run does not hold the start of the daemon. It
  gives each host 60 seconds, so one that hangs does not stop the ones after it,
  and it asks no host after 8 minutes. The hosts that were tried last come last
  in the next run. This limit is of the command itself,
  because the daemon that started it can be gone. A daemon that still runs ends
  it after 10 minutes. A record of the store keeps its state: the new
  generation, and for each host when it last accepted the new key, whether the
  old line was removed, and when a run last tried it. The record makes each step
  resumable and is also the lock: a second replacement does not start while one
  runs, and a host added while it runs gets the lines of both generations.
  1. make a new generation, next to the current one;
  2. on each host, sign in with the current key, append the new public
     line, and check a sign-in with the new key. The new line has the options of
     the old one (`from=`, `restrict`, `command=`), so the new key gets no more
     rights. When the file that Ralphy reads has no active line of the old key,
     `sshd` reads another file, so Ralphy changes nothing there and the host
     waits. `ssh` can sign in with a key of the operator's config when the host
     refuses the new one. So the sign-in is the proof only when `ssh` asked for
     the passphrase of the new key, with no agent and no shared connection:
     `ssh` asks only after the host accepted the public half (measured
     2026-12-25 with OpenSSH 8.9 and `OpenSSH_for_Windows_9.5p2`);
  3. when every host has the new line, point the pointer file at the new
     generation; from then on the tunnels use it. Before that, each run signs in
     again with the new key on each host that had the line, because somebody can
     have deleted it since then. When the host refuses the new key, the record
     says so, and the same run adds the line again with the old key. When the
     host does not answer, or the run has no time left for it, its last sign-in
     counts for 7 days, and after that the old key waits for it. With no such
     days, two laptops that are never on at the same time would keep the old key
     in use for ever. What remains: a line that somebody deleted in the 7 days
     before the switch, on a host that did not answer the run of the switch.
     Then this key no longer signs in there, and the operator adds the host
     again;
  4. on each host, remove the old line, with the remove step of ADR-0067
     §9, which deletes a line by its key body. The host writes the new text to
     a file beside the keys file and compares its size with the size that Ralphy
     sent, so a connection that ends early leaves the keys file as it was. It
     replaces the text only when the SHA-256 of the keys file is the one of the
     text that Ralphy read, because another person can add a line in between.
     When it changed, Ralphy reads it again, 3 times at most; then the host
     waits. On Linux and macOS a gap of some milliseconds stays between the
     comparison and the copy, because no lock holds the other writers.
     The old line is removed when Ralphy removed it. When it is not in the file,
     it counts as removed only when the host refuses the old key: `ssh` offers
     the public half, which needs no private one. A refusal does not prove that
     no line is left: a line in another file can have a `from=` for another
     address, that file can have wrong rights, or the service that `sshd` asks
     for keys can be down, and the host accepts the old key again later.
     When the last write into the keys file fails, that file can be damaged. The
     record then keeps the name of the file on the host that has the whole text,
     and the host is not done until a run finds one of the two whole texts in the
     keys file, the old one or the new one, or the operator adds the host again.
     Ralphy does not repair the file, because it cannot know what another person
     changed there since then. When the connection ends during that write, the
     name is lost.
- A host that was off is not tried at the moment it is on again. It is tried
  at the next start of the daemon, and when the daemon next opens its tunnel,
  which is mostly when an open ADE asks for this host. With no ADE open, it
  waits until the next start. A host whose tunnel stays up while one run failed
  also waits for the next one of the two. After a run that the tunnel of a host
  asked for, this host asks for no other one for 10 minutes, so a tunnel that
  drops often does not start a run each time.
- When Ralphy is not sure, it changes nothing on that host, keeps the old key,
  and the log says why. This includes a keys file with bytes that are not UTF-8.
- Step 3 waits for every host the daemon knows; a host that the
  operator removes leaves the wait. In step 4 the old line stays on a host
  until it answers. The old generation is deleted after step 3; the record
  keeps only its public body.
- The record keeps the public body of each old generation until every host
  that may hold it has had its old line removed. This includes a host that
  `ralphy host remove` forgot while it did not answer (ADR-0067 §9): its
  name and the body stay in the record, and the old line is removed if the
  host is added again.
- `ralphy doctor` names the hosts that the replacement still waits for, and
  the forgotten hosts that may still hold an old line. It also names a keys file
  that can be damaged, and the file with its whole text. The ADE shows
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
  it makes the tunnel fail where the operator sees it. The askpass program of
  Ralphy also replaces the one of the operator there: a jump whose own key
  needs a graphical askpass does not sign in. The operator puts that key in an
  SSH agent, or uses a jump key with no passphrase.
- An OpenSSH older than 8.4 as the client relies on the `DISPLAY` rule and on
  the new session of D4. Measured on 2026-12-25 with `OpenSSH_8.2p1` (Ubuntu
  20.04) against a scratch `sshd`, from a terminal: in the session of the
  terminal it asks there and waits; in a new session it asks the askpass
  program and signs in. On macOS the new session is not measured.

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

- D1: `a_generated_key_needs_its_passphrase` and
  `encrypting_keeps_the_public_half` (`crates/ralphy-daemon/tests/peer_key.rs`),
  with the real `ssh-keygen` of the computer.
- D2: `a_failed_encryption_keeps_the_old_key` stops after each write;
  `a_passphrase_is_never_replaced`; `a_failed_keygen_leaves_the_pointer`.
- D3: the ratchet `only_the_key_module_runs_ssh_keygen_on_the_peer_key`. It
  reads names and option words, so a program name built at run time is not
  seen.
- D4: the tests of `crates/ralphy-daemon/src/peer/askpass/tests.rs` (the exact
  prompts, the counts, a spent or late nonce, an idle connection, the limit of
  open requests). `a_stop_signal_ends_the_session_that_is_waited_for`, on Linux
  and macOS; there, the test programs that stand in for `ssh` and `ssh-keygen`
  also fail when they ask in the session of another process.
- D5: `tunnel_and_host_flow_share_the_options`,
  `the_operators_key_keeps_batch_mode`, `the_keychain_option_is_only_for_apples_ssh`
  and `every_ssh_of_host_add_gets_the_passphrase_of_the_key_in_use`;
  `ssh_keygen_gets_no_passphrase_argument` for the argv of `ssh-keygen`.
- D6, the first sealing: the tests of
  `crates/ralphy-daemon/src/peer/key/existing/tests.rs` and
  `crates/ralphy-daemon/src/sealed/first/tests/peer_key.rs`.
- D6, the replacement, with a fake host shell: the tests of
  `crates/ralphy-cli/src/host/pair/replace_key/tests.rs`, such as
  `the_pointer_waits_for_every_host`, `a_stopped_replacement_is_resumed`,
  `an_offline_host_keeps_the_old_key`, `a_forgotten_host_stays_in_the_record`,
  `a_host_added_meanwhile_gets_both_lines` and `the_new_line_keeps_the_options`.
- D6, the keys file: the tests of
  `crates/ralphy-cli/src/host/shell/tests/keys_file.rs`, with the real shell of
  the computer that runs the test, and of
  `crates/ralphy-cli/src/host/pair/replace_key/tests/keys_file.rs`.
- D6, the proof: `only_a_sign_in_with_the_new_key_puts_it_in_use`, and
  `an_old_key_is_gone_only_when_the_host_refuses_it` for the old key. The words
  of `ssh` were checked by hand with a real `sshd` of OpenSSH 8.9.
- D6, the proof before the switch: the tests of
  `crates/ralphy-cli/src/host/pair/replace_key/tests/proof.rs`.
- D6, a damaged file: `a_damaged_keys_file_stays_in_the_record`.
- D6, when it runs: `the_first_sealing_asks_for_a_new_key`,
  `a_tunnel_that_opens_retries_its_host` (a real daemon),
  `one_key_replacement_runs_at_a_time`,
  `a_host_waits_before_it_asks_for_another_run` and
  `each_host_and_the_run_have_a_limit_of_time`.
- D6, what the operator sees: `doctor_names_the_hosts_with_an_old_key`.
- D7: not checked by code: a limit stated for the docs.

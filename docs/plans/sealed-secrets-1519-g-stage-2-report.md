# Stage 2 — ssh gets the passphrase through askpass — Post-stage report

**Backlog items:** #1526
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-g.md

## Files changed
- `crates/ralphy-daemon/src/peer/askpass/ssh.rs` (new) - `sign_in_options` (the one function of the options),
  `serve_peer_key` for a flow that waits for its `ssh`, `KeyRefused` (why a sign-in with the peer key failed).
- `crates/ralphy-daemon/src/peer/askpass/registry.rs` - `Rule::peer_key`; `Registry::asked` in place of `unhandled`: it
  outlives the deadline, the secret does not.
- `crates/ralphy-daemon/src/peer/askpass.rs` - `SSH_ASKPASS` is `dispatch::ralphy_exe()`; the listener waits in `accept`.
- `crates/ralphy-daemon/src/peer/tunnel/ssh.rs` (new, from the split) - the argv, the program, the start of `ssh`.
- `crates/ralphy-daemon/src/peer/tunnel/peer_key.rs` (new) - the open key in memory, the listener of the daemon, and the
  `Ticket` of one `ssh`.
- `crates/ralphy-daemon/src/peer/tunnel.rs` - `open_peer_key`; the nonce is registered with no tunnel lock held.
- `crates/ralphy-daemon/src/peer/tunnel/found.rs`, `backoff.rs` - `Lost::PeerKey`, kept at the exit of the `ssh`.
- `crates/ralphy-daemon/src/serve/peers.rs` - opens the key and the listener before the first tunnel.
- `crates/ralphy-cli/src/host/ssh.rs` - `KeyFile` (`Operator` or `Peer`); a command with the peer key answers its `ssh`.
- Tests: `askpass/tests.rs`, `tunnel/tests.rs`, `host/ssh/tests.rs`, `tests/peer_tunnel/main.rs` and `peer_key.rs`.

`tests/peer_tunnel/by_name.rs` did not change: it has no peer key, and its argv is the same byte for byte.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C2.1 to C2.5 have the named tests; each was seen red alone (the mutations are in the commit body).

## Measured (2026-12-25)
With an `sshd` 8.9p1 of our own on a free loopback port in WSL, scratch keys, stdin closed:

| `ssh` | Prompt | A path of more than 100 bytes |
| --- | --- | --- |
| 9.5p2 (Windows) | `Enter passphrase for key '<path>':` | cut after 100 bytes, then `':` |
| 10.0p2 (Git for Windows) | the same | the same |
| 8.9p1 (Ubuntu 22.04) | the same | the same |

- A path with a space and an accent comes through whole on both programs of Windows.
- A wrong passphrase, no answer, and a host that refuses the key end with the same words:
  `Permission denied (publickey,...)`. `ssh` asks only after the host accepted the public half.
- End to end, with the real `ralphy` as `ssh-keygen` helper and askpass: a generated peer key opened a real tunnel with
  9.5p2 and with 10.0p2, in about 0.6 s each.

## Decisions
- **A cut path gets no answer.** The generation is the end of the path, so a cut path can name more than one file. The
  end reason says that the path was cut and to use a shorter path for the store. The check is on the prompt, not on the
  length of the path, so an `ssh` that does not cut keeps working.
- **"Refused passphrase" is: the nonce was answered, and `ssh` ended with `Permission denied` and `publickey` in the
  list.** The words of `ssh` alone cannot tell it. A host that wants a second factor does not list `publickey`.
- **The reason is a variant, `Lost::PeerKey(KeyRefused)`, not text in `last_said`.** Rejected: our words in `last_said`;
  the page shows it as `ssh said "..."`. For that reason the end reason is not in `said.rs`.
- **A host found by name does not try its other address after a refused passphrase:** it answered at this one.
- **A key with no passphrase (older version) uses the same options and the same nonce.** With `BatchMode=no` and no
  askpass of ours, `ssh` could open the askpass window of the operator's desktop.
- **`SSH_ASKPASS` is `dispatch::ralphy_exe()`:** `running_exe()` read once at the start of the daemon. A later read names
  `... (deleted)` on Linux after an update.
- **The pointer is read at each start of `ssh`** (ruling 5). When it cannot be read, or the new key does not open, the
  key in memory stays in use.
- **The listener waits in `accept`,** and a connection from its own `Drop` ends it. Before, it woke 50 times a second,
  which is not acceptable for the life of the daemon.

## Deviations from plan
Consequences, with the cause of each:
- `crates/ralphy-daemon/src/peer/client/status.rs` - the exhaustive match of `Lost`; a cause that ends with a period no
  longer gets a second one.
- `crates/ralphy-daemon/src/peer/client/diagnose.rs` - the doc comment of `with_lost`.
- `crates/ralphy-daemon/src/bin/ssh_test_child.rs` - the `ssh` role that the tests need.
- `crates/ralphy-daemon/tests/peer_tunnel/peer_key.rs` - C2.3 and C2.4, in a new module of `main.rs`.
- `crates/ralphy-cli/src/host/probe.rs` - a call site of `tunnel_argv`: its `ssh` needs the passphrase too.
- `crates/ralphy-cli/src/main.rs` - the doc comment that said only the password sign-in uses askpass.

## Surprises / notes
- ADR-0110 D4 does not say that `ssh` cuts the path after 100 bytes.
- Stage 3: `Ssh::run` opens the key that the pointer names (`open_peer_key`). The replacement signs in with a generation
  that the pointer does not name yet, so it needs the passphrase by path.
- A peer key of an older version whose `.pub` file is gone now stops its tunnel: `current_key` reads the public half.

- The ratchet `failure_free_text` counts every `refused(` in the daemon as a reply with free text. `Ticket::key_refused`
  has that name because `Ticket::refused`, which makes no reply, was counted in the first run of the verify script.

## Noticed, not touched
- `crates/ralphy-cli/src/host/pair/connect.rs`, `both_refused`: ADR-0110 lists its last sentence for a change. It speaks
  of the operator's own key and is still true.

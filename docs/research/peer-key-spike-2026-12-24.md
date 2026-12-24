# Peer key spike, 2026-12-24

ADR-0109 leaves the **peer key** (`ssh/peer_ed25519`) owner-only and not
sealed: `ssh` reads the file itself, the key has no passphrase, and it opens
every peer on another machine. This spike measures how the daemon could give
`ssh` a key that a copy of the store does not open. Every probe is
throwaway code. The scripts are in
[peer-key-spike-2026-12-24/](./peer-key-spike-2026-12-24/).

## Setup

- Server: a user-level `sshd` on a Mac
  ([mac-sshd.sh](./peer-key-spike-2026-12-24/scripts.md#mac-sshdsh)), on
  `127.0.0.1:2299` only, with its own host key and its own `authorized_keys`
  that held only the two throwaway public keys. The Windows machine reached it
  through an `ssh -L` forward; WSL uses mirrored networking, so it reached the
  same forward. Nothing listened on the LAN, and the real `authorized_keys`
  and the real peer key were not changed.
- Two throwaway ed25519 keys: one with a passphrase, one with none.
- An askpass helper that logs each call and prints the passphrase from a
  file. It stands in for `ralphy` opening a sealed passphrase:
  [askpass.rs](./peer-key-spike-2026-12-24/askpass.rs) (built with `rustc`)
  and [askpass.bat](./peer-key-spike-2026-12-24/askpass.bat).
- Every case runs with stdin closed and no terminal, as the daemon runs
  `ssh`, and with the options of the tunnel that matter here
  (`StrictHostKeyChecking=yes`, a known hosts file of its own) plus
  `PreferredAuthentications=publickey`, `NumberOfPasswordPrompts=1`,
  `IdentitiesOnly=yes`.
- Clients: `OpenSSH_for_Windows_9.5p2` (Windows 11), `OpenSSH_8.9p1`
  (Ubuntu 22.04 on WSL), `OpenSSH_8.6p1` (macOS 12.7.6, from an SSH session
  with no terminal). Drivers:
  [win_cases.py](./peer-key-spike-2026-12-24/win_cases.py) and
  [unix_cases.sh](./peer-key-spike-2026-12-24/scripts.md#unix_casessh).

## Results

| # | Case | Windows 9.5p2 | WSL 8.9p1 | macOS 8.6p1 |
| --- | --- | --- | --- | --- |
| 1 | Key with no passphrase, `BatchMode=yes` | connects | connects | connects |
| 2 | Key with a passphrase, `BatchMode=yes`, `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force` | refused; the helper is never called | the same | the same |
| 3 | Key with a passphrase, `BatchMode=no`, `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force` | connects; the helper is called once | connects; called once | connects; called once |
| 4 | Case 3 with a wrong passphrase | refused; the helper is called once | the same | the same |
| 5 | Case 3 with no `SSH_ASKPASS_REQUIRE` and no `DISPLAY` | refused; not called | refused; not called | refused; not called |
| 6 | Case 3 with no `SSH_ASKPASS_REQUIRE` and `DISPLAY=:0` | not measured | connects; called once | connects; called once |
| 7 | A private agent on its own socket, the key added from stdin (`ssh-add -`), then `ssh` with `BatchMode=yes` and `IdentityAgent=<socket>`; only the public half on disk | `ssh-agent.exe` does not run as a private process without elevation ("cannot create agent root reg key, ERROR:5") | connects | connects |
| 8 | The key on a file descriptor (`-i /dev/fd/3`) | - | refused: `ssh` closes the descriptor first | refused: the same |
| 9 | The key on stdin (`-i /dev/stdin`) | - | refused ("error in libcrypto") | refused: mode 0660 of the pipe is "too open" |

More on case 3 on Windows: it connects with the helper as an `.exe` or a
`.bat`, and from a process started with `CREATE_NO_WINDOW` or with
`DETACHED_PROCESS` (no console at all). The helper receives one argument,
the prompt `Enter passphrase for key '<path>':` (with a space at the end).

## ssh-keygen through the same helper

`-N <passphrase>` and `-P <passphrase>` would put the secret in an argv.
`ssh-keygen` with neither, stdin closed, no terminal, and the same
`SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force`:

| # | Case | Windows 9.5p2 (`DETACHED_PROCESS`) | WSL 8.9p1 |
| --- | --- | --- | --- |
| K1 | Generate a key (`-t ed25519 -f <path>`) | the helper is called twice ("Enter passphrase", "Enter same passphrase again"); the key does not open with an empty passphrase and opens with the helper's | the same |
| K2 | Add a passphrase to a key that has none (`-p -f <path>`) | the helper is called twice ("Enter new passphrase", "Enter same passphrase again"); the public half does not change | the same |

Not measured on macOS.

## What this means for the decision

- The tunnel's `BatchMode=yes` (`crates/ralphy-daemon/src/peer/tunnel.rs`)
  stops every way to give a passphrase. A key with a passphrase needs
  `BatchMode=no`, with the options that keep every other prompt away:
  `StrictHostKeyChecking=yes` (already set), `PreferredAuthentications=publickey`
  and `NumberOfPasswordPrompts=1`. The helper should answer only the
  passphrase prompt of the peer key and refuse any other prompt.
- **One shape works on the three clients:** `SSH_ASKPASS` naming the
  `ralphy` binary, with `SSH_ASKPASS_REQUIRE=force` (OpenSSH 8.4 and later).
  The key file stays encrypted on disk, and its passphrase is a sealed secret
  that the helper opens.
- An OpenSSH older than 8.4 as the client (Ubuntu 20.04 has 8.2) ignores
  `SSH_ASKPASS_REQUIRE`. It uses the helper when `DISPLAY` is set and there
  is no terminal; case 6 measured this on 8.9 with no
  `SSH_ASKPASS_REQUIRE`, not on 8.2 itself.
- A private agent works on Linux and macOS with no root and keeps the
  private key off the disk, but on Windows the OpenSSH agent cannot run as a
  private process; Ralphy would have to serve the agent protocol on its own
  named pipe, which was not measured.
- A key on a file descriptor or on stdin does not work.

Not measured: a Ralphy agent on a Windows named pipe, OpenSSH 8.2 as the
client, the macOS daemon as a LaunchAgent (the Mac cases ran in an SSH
session with no terminal), and the CLI flows that run `ssh` when a host is
added.

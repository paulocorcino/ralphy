# Stage 1 — Shared-host posture at install and the start gate — Post-stage report

**Backlog items:** #1127
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-d.md

## Files changed

- `crates/ralphy-cli/src/daemon/shared_host.rs` (new): `HostFacts`, `is_shared`, the pure
  parsers `person_accounts_in_passwd`, `person_accounts_in_dscl`, `person_profiles`,
  `neighbor_answers`, `session_answers` (`GET /api/session` JSON with `authed`), `host_facts`,
  the per-OS readers (`/etc/passwd`, `dscl`, the Windows `ProfileList` through `windows-sys`
  in an inline `profile_list` module), `authenticator_armed`, `check_login_ready` and the
  message `NO_AUTHENTICATOR`.
- `crates/ralphy-cli/src/daemon/shared_host/tests.rs` (new): C1.1–C1.4, C1.11, and the
  refusal rule of `check_login_ready`.
- `crates/ralphy-cli/src/daemon/first_start/install_port.rs`: `Posture` and
  `settle_posture(store, facts, port)`; tests C1.5, C1.6, C1.10.
- `crates/ralphy-cli/src/daemon/first_start.rs`: `install()` gathers `HostFacts`, calls
  `settle_posture`, then `install_with(posture, register, start, out)`; the summary line
  replaces `port: N`; `NEXT_STEPS` names `ralphy daemon setup`; test C1.7.
- `crates/ralphy-cli/src/daemon.rs`: `mod shared_host;`; `--bind` is `Option<IpAddr>`;
  `run()` calls `check_login_ready` first, then `locate::listen_bind`.
- `crates/ralphy-cli/src/daemon/locate.rs`: `listen_bind(flag, toml)` (flag > stored >
  127.0.0.1); test C1.9.
- `crates/ralphy-daemon/src/listen.rs`: `stored_bind`, `store_bind`; `store_port` and
  `store_bind` share `store_key`.
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs`: the parse test follows the optional
  `--bind` (renamed `daemon_bind_is_optional_and_parses`).
- `crates/ralphy-cli/tests/verbs/daemon_posture.rs` (new) and `main.rs`: C1.8.
- `changelog.d/1127.md` (new): `kind: security`.

## Gate results

- `cargo run -q -p xtask -- gate --fast`: pass (exit 0). The first attempt was red on clippy
  `single_match_else` and `indexing_slicing` in new lines; both were fixed.
- `cargo nextest run -p ralphy-cli --locked`: 902 passed, 2 skipped.
- Windows suite `cargo nextest run --workspace --locked`, `cargo test --doc --workspace
  --locked`, `changelog --check`: all pass (4035 passed, 14 skipped; doctests exit 0;
  9 fragments parse).

## Acceptance criteria audit

- C1.1–C1.11: each named test passes (`cargo nextest run -p ralphy-cli --locked`).
- C1.12: `changelog.d/1127.md` has `kind: security`; `changelog --check` passes.
- Red runs (relaunch, all 13 new tests): each mutation failed only its own test, out of
  the 13 new tests. Run with `target/d1127-red.py`. The lines are in the commit body.

## Deviations from plan

- **A blocked install does not register the autostart.** The plan says a shared install
  with no seed registers the autostart, and that the second `install` starts the daemon.
  With the existing `after_registration`, the second install finds the registration and
  does not start (`AlreadyRegistered`). Literal shape: when `settle_posture` says the
  daemon may not start, `install_with` prints the summary and the next steps and returns
  before `register`. Rejected: starting on a second install when no daemon answers; it
  changes the behavior of every single-user install and an existing test pins it.
  This also keeps a logon from starting a daemon that refuses to start.
- `settle_posture` takes `(store, facts, port)`, not a start closure; the start closure is
  in `install_with`, which C1.7 drives.
- A stored `bind` is kept: `install` writes `0.0.0.0` only when no address is stored, so a
  hand-edited LAN address stays. The single-user summary shows the stored address, else
  127.0.0.1.

- This stage ran twice. The first executor session ended in the middle of the stage, and
  its work stayed in the working tree. The relaunch kept that work, ran the red runs again,
  ran the gates, and committed.

## Surprises / notes

- `neighbor_answers` probes the 9 other ports of the range with a 300 ms TCP check before
  the HTTP check, so a Windows install does not wait about 2 s on each closed port.
- Noticed, not touched: on Windows, a WSL daemon of the same person with mirrored
  networking can answer on 127.0.0.1 in the range and be counted as a neighbor; only the
  WSL side ignores the signal.
- The Linux and macOS readers are compiled only by the release workflow (manual check).

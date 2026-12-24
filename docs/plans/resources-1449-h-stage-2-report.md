# Stage 2 — Listening sockets on macOS — Post-stage report

**Backlog items:** #1457
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-h.md

## Files changed
- `crates/ralphy-machine/src/ports/macos.rs` (replaces the stub): `#[repr(C, packed(4))]` mirrors of `xinpgen`,
  `xinpcb_n` (`bsd/netinet/in_pcb.h`), `xsocket_n` (`bsd/sys/socketvar.h`) and `xtcpcb_n`
  (`bsd/netinet/tcp_var.h`, the members up to `t_state`, then the rest as 41 words), all from xnu-8019.41.5
  (macOS 12) under the headers' `#pragma pack(4)`; a const block ties their sizes to 24, 104, 76 and 204 bytes.
  Pure `pub fn pcblist_n(buffer) -> Listeners`: each record is taken by its `len` (checked against the buffer
  and against the mirror of its kind), stepped by `ROUNDUP64`; `XSO_INPCB` starts a socket (local port in
  network order, `inp6_local` or the IPv4 word of `in_addr_4in6` by `INP_IPV6`), `XSO_SOCKET` gives
  `so_last_pid` and `so_uid`, `XSO_TCPCB` closes it and gives a row when `t_state` is `TCPS_LISTEN`; any other
  kind is skipped by its length; the closing `xinpgen` is the 24-byte record that ends the buffer. macOS
  `native`: `sysctlbyname("net.inet.tcp.pcblist_n")`, size asked first, room for 1/8 more, retried up to 3
  times on `ENOMEM`; `ENOENT` is `NotOnThisSystem`, `EPERM`/`EACCES` `NotAllowed`, any other error `Failed`.
  Other systems keep "not read on this system yet".
- `crates/ralphy-machine/src/ports/macos_tests.rs` (new): C2.1–C2.3.
- `crates/ralphy-machine/tests/fixtures/ports/macos/`: `pcblist-n.bin` (7 sockets, 6 LISTEN and one
  ESTABLISHED), `pcblist-n-cut.bin` (the same buffer cut inside the `xsocket_n` of the fifth socket),
  `pcblist-n-unknown-kind.bin` (two sockets with a record of kind `0x400`, length 20, between them).

## Gate results
- Windows: `cargo clippy -p ralphy-machine --locked --all-targets -- -D warnings` clean.
- macOS: `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings`
  clean.
- `cargo fmt --check`, `oversized --check`, `complexity --check --base main` (`pcblist_n` scores 8): pass.
- Suite `cargo nextest run -p ralphy-machine --locked --retries 2`: 43 passed, no retry.
- The full gate and the proofs: the verify script after the commit (its stamp).

## Acceptance criteria audit
- [x] C2.1 `pcblist_n_gives_each_listener_and_its_pid`
- [x] C2.2 `a_short_pcblist_n_record_stops_the_walk`
- [x] C2.3 `an_unknown_pcblist_n_kind_is_skipped`

Each was red against the Stage 1 stub, and red alone under one mutation (in the commit body).

## Deviations from plan
- `crates/ralphy-machine/src/ports.rs` — the walk must compile everywhere, so `mod macos` lost its `#[cfg]`
  and became `pub mod macos` like `linux` and `windows`; C2.2 asks for the reason "short record", so `Why`
  gained `ShortRecord` (`ShortTable` says "short table"); the doc of `Listener::uid` now names macOS too.
- The fixtures are not recorded on a Mac (parent ruling 2026-12-23: no stage reaches the Mac). A throwaway
  Python script outside the repo built them from the xnu-8019.41.5 layout above, as `get_pcblist_n`
  (`bsd/netinet/in_pcblist.c`) writes them: documentation addresses (`192.0.2.10`, `198.51.100.7`,
  `2001:db8::5`), made-up PIDs (`4101`–`4404`; `1` for the launchd sockets of port 22) and uids `0` and `501`.

## Decisions
- **The PID of a socket is `so_last_pid`**, the process that last used it, as `netstat -anv` shows in its pid
  column. Rejected: `so_e_pid` — it names the process a socket is delegated to, and is not the plan's
  "launchd's socket shows pid 1".
- **The closing `xinpgen` is the 24-byte record that ends the buffer.** Rejected: netstat's rule "a record of
  24 bytes or less ends the list" — it ends the walk at an unknown record of 20 bytes, which C2.3 says to skip.
- **Mirrors are read by `offset_of!` on bytes**, after a length check, with no cast of the buffer (the shape of
  Stage 1's Linux reply): the read needs no `unsafe` and no aligned buffer.

## Surprises / notes
- In xnu-8019.41.5 `xsocket_n` ends at `so_e_pid` (76 bytes); later XNU versions add members after it. The
  walk takes each record by its own `len`, so a longer record still reads.
- The real check is a person's run on a Mac: `cargo test -p ralphy-machine --test probe -- --ignored
  --nocapture` (`probe_ports_on_this_machine`), which should list port 22 with pid 1. No Mac ran this code.

## Noticed, not touched
- Nothing new.

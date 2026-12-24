# Stage 1 — Listening sockets on Windows and Linux — Post-stage report

**Backlog items:** #1457
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-h.md

## Files changed
- `crates/ralphy-machine/src/ports.rs` (new): `Listener {port, address, reach, pid, uid, service, unit}`,
  `Reach {ThisMachine, Network}` (`Reach::of`: loopback is `ThisMachine`), `Why` (the reason of each unknown
  fact, with `text()`), `Fact<T> = Result<T, Why>`, `Listeners {rows, cut}`, `read()` that picks the reader of
  the platform.
- `crates/ralphy-machine/src/ports/windows.rs` (new): pure `table(bytes, Family, service)` over a
  `TCP_TABLE_OWNER_MODULE_LISTENER` table (row count checked against the byte length), `module_name` (reads the
  name only inside the call's buffer); Windows `native`: `GetExtendedTcpTable` v4/v6 and
  `GetOwnerModuleFromTcpEntry` / `GetOwnerModuleFromTcp6Entry` per row (error 5 or an empty name is
  `NotAllowed`). Const asserts tie the row sizes to the `windows-sys` structs.
- `crates/ralphy-machine/src/ports/linux.rs` (new): pure `dump(buffer) -> Batch` (netlink messages, the
  `inet_diag_msg` offsets, attribute 21), `listeners(sockets, &Owners)` (PID by inode; `OtherUser` /
  `NoProcess`; unit through `cgroup::holder`, the rule of phase G); Linux `native`: the `sock_diag` dump of v4
  and v6 (`#[repr(C)]` `inet_diag_req_v2` request, 1 s receive time limit), the walk of `/sys/fs/cgroup` (or
  `/sys/fs/cgroup/unified`) keyed by inode, the socket inodes of this user's processes.
- `crates/ralphy-machine/src/ports/macos.rs` (new): stub, no row and `cut: Some(Why::NotReadYet)`.
- `crates/ralphy-machine/src/ports/tests.rs` (new): C1.1–C1.6.
- `crates/ralphy-machine/src/lib.rs`: `pub mod ports;`.
- `crates/ralphy-machine/Cargo.toml`: `Win32_Networking_WinSock` (`Win32_NetworkManagement_IpHelper` was there);
  a Linux-only dependency on `ralphy-proc-util`.
- `crates/ralphy-machine/tests/fixtures/ports/`: `windows-tcp4.bin`, `windows-tcp6.bin`, `linux-sock-diag.bin`,
  `linux-sock-diag-no-cgroup-id.bin`, `linux-cgroup-dirs.txt`.
- `crates/ralphy-proc-util/src/process.rs`: `socket_inode(link)` (pure, every platform) and
  `socket_inodes(pid)` (Linux).
- `crates/ralphy-machine/tests/probe.rs`: `probe_ports_on_this_machine`, called from the one ignored test.
- `Cargo.lock`: the new edge `ralphy-machine -> ralphy-proc-util`.

## Gate results
- Windows: `cargo clippy -p ralphy-machine -p ralphy-proc-util --all-targets --locked -- -D warnings` clean.
- macOS: `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings` clean.
- Linux (WSL, scratch target dir in WSL's own file system, deleted after): clippy of both crates clean; the
  suites of both crates 151 passed; the probe passed (15 listeners, 24.8 ms per read; PIDs of this user's
  sockets, units from the cgroup).
- Windows probe: passed (34 listeners, 3.1 ms per read with the owner module of each row; 24 named, 10
  `NotAllowed`).
- Suites `cargo nextest run -p ralphy-machine -p ralphy-proc-util --locked --retries 2`: 156 passed, no retry.
- `xtask` ratchets run alone: `process_walk`, `machine_reads`, `skipped_tests` (IGNORED_TESTS stays 16),
  `crate_dependencies`: pass. `complexity --check --base main`: pass. jscpd against `main`: no new clone (22).
- The full gate and the proofs: the verify script after the commit (its stamp).

## Acceptance criteria audit
- [x] C1.1 `windows_table_gives_each_listener_and_its_reach`
- [x] C1.2 `a_short_windows_table_gives_no_row`
- [x] C1.3 `sock_diag_dump_gives_each_listener_and_its_unit`
- [x] C1.4 `a_truncated_sock_diag_message_stops_the_parse`
- [x] C1.5 `a_kernel_without_cgroup_id_gives_an_unknown_owner`
- [x] C1.6 `only_own_user_sockets_get_a_pid`
- [x] C1.7 `a_socket_fd_link_gives_its_inode`

Each was seen red alone (mutations in the commit body).

## Deviations from plan
- `crates/ralphy-proc-util/src/process/tests.rs` — the test module of a listed file: C1.7 lives there.
- `crates/ralphy-machine/src/parse.rs` — jscpd found the `u16_at`/`u32_at` readers of `ports/linux.rs` to be a
  new clone of `network.rs`: one rule, so the three readers moved here as `pub(crate)` functions.
- `crates/ralphy-machine/src/network.rs` — the same jscpd consequence: its `macos` module imports the readers
  from `parse` instead of its own copy.
- The recorders were throwaway Python scripts (ctypes on Windows, an `AF_NETLINK` socket in WSL) in a temp
  directory outside the repo, never committed; WSL ran them in a scratch dir in its own file system, deleted
  after. The WSL peer daemon was not touched.

## Decisions
- **`ralphy-machine` depends on `ralphy-proc-util`, on Linux only** — shape:
  `[target.'cfg(target_os = "linux")'.dependencies] ralphy-proc-util.workspace = true`, and the Linux reader
  calls `process::table()` and `process::socket_inodes(pid)`. Rejected: the daemon joins PIDs to sockets in
  stage 3 — `read()` could then not give the PID the stage asks for. ADR-0107 D2 and `crate_dependencies`
  already allow this one edge.
- **The `inet_diag_msg` reply is read by field offsets** with a length check, and only the request is a
  `#[repr(C)]` struct. Rejected: casting the reply buffer to a `#[repr(C)]` struct — it needs `unsafe` and an
  aligned buffer for each message, and the pure parser must run on every platform.
- **PID rule on Linux:** a socket gets the PID of the process of this user that holds its inode, whatever the
  socket's uid; with no such process it is `NoProcess` for this user's socket and `OtherUser` for another's.
  Rejected: a PID only when the socket's uid is this user's — it hides a socket that root opened and passed to
  a process of this user (socket activation).
- **A cgroup id that no directory of the walk has is `GroupNotFound`.** WSL runs the distribution in a cgroup
  namespace: the kernel's root cgroup (id 1) is not under `/sys/fs/cgroup` there.

## Data replaced in the fixtures
- Windows tables (this machine, 21 v4 and 13 v6 rows, all LISTEN): each address that is not a wildcard or a
  loopback became `192.0.2.1`–`192.0.2.4` or `2001:db8::1`; every PID became a made-up one (`1000` + 100 per
  process, the same process keeps one value); the scope ids, the remote fields, the creation times and the
  owner module bytes are zero. The byte layout and the ports are kept.
- Linux dump (WSL, 8 v4 and 7 v6 LISTEN sockets): addresses as above (`192.0.2.1`, `192.0.2.2`,
  `2001:db8::1`); uids `0`, `1000`, `101` became `2000`, `2001`, `2002`; inodes became `30001`–`30015`; the
  cookies became small numbers and the interface indexes zero. Attribute 21 is kept as recorded. The file
  without attribute 21 is the same dump with that attribute removed and each message length fixed.
- The cgroup listing is not the recorded one: it holds only generic units at the recorded ids
  (`/system.slice/ssh.service` at the id of a service of this machine, `/system.slice/systemd-resolved.service`,
  `/user.slice/user-2001.slice/...` with the made-up uid). No user name, host name or interface name is in any
  fixture.

## Surprises / notes
- In WSL the cgroup of a root socket can be id 1, outside the namespace's view: it reads as
  `GroupNotFound` ("the owner's group is not visible here").
- The Linux read costs about 25 ms in WSL, most of it the process table and the open files of each process;
  stage 3 reads it every 10 s only while the sub-tab is open.
- Stage 2 replaces `ports/macos.rs`; `ports.rs` compiles it for every system that is not Windows or Linux.

## Noticed, not touched
- `docs/ARCHITECTURE.md:262` still calls listening ports "planned"; the phase that ships the sub-tab updates it.

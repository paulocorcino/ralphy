# Stage 2 — Disks and network interfaces on three systems — Post-stage report

**Backlog items:** #1455
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-f.md

## Files changed

- `crates/ralphy-machine/Cargo.toml`: `windows-sys` features
  `Win32_NetworkManagement_IpHelper`, `Win32_NetworkManagement_Ndis`,
  `Win32_Security` (`CreateFileW` needs it), `Win32_System_IO`,
  `Win32_System_Ioctl`; macOS: `objc2-io-kit = "0.3"` (`std`, `libc`) and
  `objc2-core-foundation = "0.3.2"` (`CFBase`, `CFDictionary`, `CFNumber`,
  `CFString`); the description names disks and network.
- `Cargo.lock`: `objc2-io-kit 0.3.2`; `ralphy-machine` lists it and
  `objc2-core-foundation` (already in the lock through `ralphy-tray`).
- `crates/ralphy-machine/src/lib.rs`: `pub mod disks; pub mod network; mod
  timed; pub mod uptime;`; re-exports `Disk`, `DiskCounters`, `Disks`,
  `Interface`, `InterfaceCounters`, `Network`, `Uptime`; the one rate rule
  `per_second` (a counter that went back or no time gives `None`) and
  `with_previous` (a device is followed by name); the doc of
  `Unknown::TimedOut` says "the system did not answer in time".
- `crates/ralphy-machine/src/timed.rs` (new): `TIME_LIMIT` (1 s) and `Timed`:
  a read on its own thread, `TimedOut` past the limit; while one read is
  still blocked, the next one is `TimedOut` at once with no new thread.
- `crates/ralphy-machine/src/disks.rs` (new): `BusyTime` (`InFlightMs`,
  `Idle`, `NotGiven`), `DiskCounters`, `Disk` (`busy: Known<Option<f64>>`,
  `read_per_second`, `written_per_second`, `model`), `between`,
  `busy_share`, `percent`, the reader `Disks` (native read through `Timed`,
  state moved into the read and back); parsers `linux::diskstats` (no
  partition, no `ram`/`loop`/`zram`/`dm-`/`md`/`sr`/`fd`/`nbd`),
  `windows::{Performance, counters, product_id}`,
  `macos::{BYTES_READ, BYTES_WRITTEN, counters}`.
- `crates/ralphy-machine/src/disks/native_windows.rs` (new):
  `\\.\PhysicalDriveN` opened with no access right, `IOCTL_DISK_PERFORMANCE`,
  the model by `IOCTL_STORAGE_QUERY_PROPERTY` once per disk.
- `crates/ralphy-machine/src/disks/native_linux.rs` (new): `/proc/diskstats`,
  the model from `/sys/block/<name>/device/model` once per disk.
- `crates/ralphy-machine/src/disks/native_macos.rs` (new): IOKit
  `IOBlockStorageDriver` `Statistics`, the BSD name of the child media, the
  `Product Name` of the parent's `Device Characteristics`.
- `crates/ralphy-machine/src/network.rs` (new): `InterfaceCounters`,
  `Interface`, `between`, the reader `Network`; `linux::net_dev` (no `lo`),
  `windows::keeps` (hardware, not a filter row, not loopback or tunnel),
  `macos::iflist2` (a record shorter than its header ends the parse); the
  natives: `GetIfTable2` once (again every 60 readings or after a failed
  entry), then `GetIfEntry2` per kept interface; `/proc/net/dev`;
  `sysctl NET_RT_IFLIST2`.
- `crates/ralphy-machine/src/uptime.rs` (new): `Uptime`, `read`;
  `linux::{up_seconds, threads}`; Windows `GetTickCount64` and
  `GetPerformanceInfo` (process and thread counts); macOS `kern.boottime`
  (counts `NotSupported`); Linux processes `NotSupported`.
- Tests (new): `src/disks/tests.rs` (C2.1, C2.2, C2.3, C2.8),
  `src/network/tests.rs` (C2.4, C2.5, C2.6), `src/timed/tests.rs` (C2.7),
  `src/uptime/tests.rs` (C2.10).
- Fixtures (new, hand-written, no data of this machine):
  `tests/fixtures/disks/{diskstats-a.txt, diskstats-b.txt,
  windows-disk-perf.json, macos-block-storage.json}`,
  `tests/fixtures/network/{net-dev-a.txt, net-dev-b.txt, windows-if-rows.json,
  macos-iflist2-a.bin, macos-iflist2-b.bin}`.
- `crates/ralphy-machine/tests/probe.rs`: the one ignored test calls the new
  helpers `probe_disks_on_this_machine` and `probe_network_on_this_machine`
  and prints `uptime::read()`; no new `#[ignore]` test.

## Gate results

- `cargo deny check bans licenses sources` after adding `objc2-io-kit`:
  `bans ok, licenses ok, sources ok`; `deny.toml` unchanged.
- `cargo nextest run -p ralphy-machine --locked`: 26 passed, 1 skipped (the probe).
- `cargo clippy -p ralphy-machine --all-targets -- -D warnings` (Windows): clean.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --all-targets`
  (`target/mac-clippy`): clean.
- `cargo-zigbuild clippy --target x86_64-unknown-linux-gnu -p ralphy-machine
  --all-targets`: clean.
- `xtask oversized --check`: ok; `xtask complexity --check --base main`: no
  function over 10 (`disks/native_windows.rs: read` is at 10).
- `typos crates/ralphy-machine`: clean.
- `gate --fast` and the proofs: the verify script's stamp. Its first run
  failed on `taplo-fmt` only (the `objc2-io-kit` line of `Cargo.toml` was
  one long line); `taplo fmt` wrote the format into the stage commit and the
  script ran again.

Red, one production mutation each, only the named test failed:

- red: disks.rs `field(10)` -> `field(9)` fails two_diskstats_readings_give_busy_and_bytes_per_second
- red: disks.rs `span.checked_sub(idle.min(span))` -> `Some(idle.min(span))` fails two_windows_disk_records_give_busy_and_bytes_per_second
- red: disks.rs `BYTES_READ = "Bytes (Read)"` -> `"Bytes (Write)"` fails two_macos_disk_statistics_give_bytes_per_second
- red: network.rs `fields.nth(7)` -> `fields.nth(6)` fails two_net_dev_readings_give_send_and_receive_rates
- red: network.rs drop `&& flags & FILTER == 0` fails the_windows_interface_list_keeps_hardware_interfaces
- red: network.rs `RECEIVED = 32 + 64` -> `32 + 56` fails two_iflist2_readings_give_send_and_receive_rates
- red: timed.rs `unwrap_or(Err(Unknown::TimedOut))` -> `Failed` fails a_read_past_its_time_limit_is_unknown
- red: lib.rs `later.checked_sub(earlier)?` -> `later.wrapping_sub(earlier)` fails a_counter_that_went_back_gives_no_rate
- red: uptime.rs `let (_, total)` -> `let (total, _)` fails the_linux_uptime_and_thread_count_are_read_from_proc

## Acceptance criteria audit

- [x] C2.1 `two_diskstats_readings_give_busy_and_bytes_per_second`: sda 25 %,
  1 MiB/s read, 2 MiB/s written; nvme0n1 50 %; `ram*`, `loop0` and the
  partitions left out.
- [x] C2.2 `two_windows_disk_records_give_busy_and_bytes_per_second`: busy as
  1 - idle / query time (25 %, 0 %).
- [x] C2.3 `two_macos_disk_statistics_give_bytes_per_second`: read and write
  speed; busy is `NotSupported`.
- [x] C2.4 `two_net_dev_readings_give_send_and_receive_rates`: `lo` left out.
- [x] C2.5 `the_windows_interface_list_keeps_hardware_interfaces`: keeps
  `Ethernet`, `Wi-Fi`; drops filter rows, `vEthernet`, loopback and tunnel
  rows (also with the hardware flag set).
- [x] C2.6 `two_iflist2_readings_give_send_and_receive_rates`: every cut of
  the buffer parses with no panic; a record length of 2 ends the parse.
- [x] C2.7 `a_read_past_its_time_limit_is_unknown`: `TimedOut` after 1 s; the
  next read while blocked is `TimedOut` at once; after the release it answers.
- [x] C2.8 `a_counter_that_went_back_gives_no_rate`: a lower read count and a
  lower idle time give `None`, the other speed still known.
- [x] C2.9 `fn probe_network_on_this_machine` in `tests/probe.rs`.
- [x] C2.10 `the_linux_uptime_and_thread_count_are_read_from_proc`.

Manual verification: the probe
(`cargo test -p ralphy-machine --locked --test probe -- --ignored --nocapture`).
The disk model strings are replaced by `<model>` here.

Windows 11 (this machine):

```
one read of the disks: 271.8µs
Disk { name: "Disk 0", model: Some(<model>), busy: Ok(Some(1.94)), read_per_second: Some(241548), written_per_second: Some(610012) }
Disk { name: "Disk 1", model: Some(<model>), busy: Ok(Some(0.04)), read_per_second: Some(0), written_per_second: Some(0) }
one read of the network interfaces: 297.8µs
Interface { name: "Ethernet", received_per_second: Some(0), sent_per_second: Some(0) }
Interface { name: "Ethernet 2", received_per_second: Some(0), sent_per_second: Some(0) }
Interface { name: "Ethernet 3", received_per_second: Some(0), sent_per_second: Some(0) }
Interface { name: "Wi-Fi", received_per_second: Some(10742), sent_per_second: Some(98908) }
Uptime { up_seconds: Ok(646113), processes: Ok(529), threads: Ok(9943) }
test a_live_reading_has_cpu_and_memory ... ok
```

WSL 2 (scratch target dir in WSL's own file system, removed after; the
operator's peer daemon not touched):

```
one read of the disks: 362.941µs
Disk { name: "sda", model: Some("Virtual Disk"), busy: Ok(Some(0.0)), read_per_second: Some(0), written_per_second: Some(0) }
... sdb to sdf, the same shape
one read of the network interfaces: 137.153µs
Interface { name: "eth0", received_per_second: Some(0), sent_per_second: Some(0) }
... eth1, eth2, eth3
Interface { name: "loopback0", received_per_second: Some(701), sent_per_second: Some(1706) }
Interface { name: "eth4", received_per_second: Some(1985), sent_per_second: Some(128633) }
Interface { name: "tailscale0", received_per_second: Some(451), sent_per_second: Some(118007) }
Uptime { up_seconds: Ok(612962), processes: Err(NotSupported), threads: Ok(1019) }
test a_live_reading_has_cpu_and_memory ... ok
```

macOS: not run (no Mac here); the native code is checked by the macOS clippy
only.

## Deviations from plan

- `crates/ralphy-machine/src/disks/native_windows.rs` — cause: the 500-line
  cap; `disks.rs` with the three native reads would be about 660 lines, so
  each native read is a sibling file of `disks.rs` (ADR-0022).
- `crates/ralphy-machine/src/disks/native_linux.rs` — cause: the same split.
- `crates/ralphy-machine/src/disks/native_macos.rs` — cause: the same split.
- The macOS fixture is two files, `macos-iflist2-a.bin` and
  `macos-iflist2-b.bin` (two readings, as `diskstats-a/b`), not one
  `macos-iflist2.bin`; both are under the listed `tests/fixtures/network/`.
  They are built by hand from the `if_msghdr2`, `if_data64` and `sockaddr_dl`
  layout (checked against `libc` 0.2.191's Apple definitions), not recorded:
  there is no Mac here. Each has `lo0` (loopback), `en0`, an `RTM_NEWADDR`
  record (192.0.2.10, a documentation address) and `en1`, with no link-layer
  address.
- A direct macOS dependency on `objc2-core-foundation` next to `objc2-io-kit`
  (Decision below).

## Decisions

- **`objc2-core-foundation` 0.3.2 as a direct macOS dependency.** Shape:
  `objc2-core-foundation = { version = "0.3.2", default-features = false,
  features = ["std", "CFBase", "CFDictionary", "CFNumber", "CFString"] }`.
  `objc2-io-kit` returns registry properties as CF types, and reading a
  `CFDictionary`, `CFNumber` or `CFString` needs this crate; it is the crate
  `objc2-io-kit` itself depends on, already in the lock through `ralphy-tray`,
  so no new package enters the tree. Rejected: hand-written
  `CFDictionaryGetValue`/`CFNumberGetValue` bindings — more `unsafe` with no
  type check, the property P6 rejects.
- **`Disk::busy` is `Known<Option<f64>>`.** `Err(NotSupported)` where the
  system gives no busy time (macOS), `Ok(None)` for the first reading or a
  counter that went back. Rejected: a plain `Option<f64>` — Stage 3 could not
  tell "this system has none" from "wait for the second reading".
- **A disk has a `model`** (`Option<String>`), read once per disk, because
  Stage 4 (C4.1) shows a disk's name and model.

## Surprises / notes

- WSL with mirrored networking shows `loopback0` (an interface WSL mirrors
  from Windows, not the kernel's `lo`) and `tailscale0`; the claim leaves out
  `lo` only, so they show.
- Windows keeps three `Ethernet` adapters with no traffic on this machine
  (hardware adapters with no cable); a later stage may hide an interface that
  is not connected (`MediaConnectState`).
- The Windows disk read opens `\\.\PhysicalDrive0..` until 4 numbers in a row
  are missing; a disk that opens but gives no `DISK_PERFORMANCE` (counters
  off) makes the whole read `NotAllowed` when no disk gives counters.
- The reader keeps no history: `Disks` and `Network` hold the previous
  counters only; the sampler of Stage 3 owns the rhythm.

## Noticed, not touched

- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts:110`: the text of
  `timed_out` is "The read took too long"; the plan's text is "the system did
  not answer in time". A UI text choice for Stage 4.
- `crates/ralphy-machine/src/cpu.rs` `busy_share` and `disks.rs` `percent`
  both turn a part of a whole into a percent with two decimals at most 100:
  one rule in two places (AGENTS.md, duplication). `cpu.rs` is outside this
  stage's files.
- The free space of a disk (C4.1) comes from E's volumes, which are listed by
  mount, not by physical disk: matching a volume to a `Disk` is not done here.

# Stage 1 — The memory state and the local fixed volumes of a reading — Post-stage report

**Backlog items:** #1454
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-e.md

## Files changed
- `crates/ralphy-machine/src/memory_state.rs` (new) — `Level`, `ShortOf`, `MemoryState`, `System`
  (with `System::THIS`), `MemoryInputs { system, memory, pressure }`, `MemoryInputs::read(memory)`
  and `MemoryInputs::state(previous)`: the D9 table per system with 5-point hysteresis, in
  hundredths of a percent (integer compares).
- `crates/ralphy-machine/src/memory_state/tests.rs` (new) — C1.1–C1.4 and C1.8 as tables of
  (state before, inputs, state after).
- `crates/ralphy-machine/src/memory.rs` — `Pressure { Normal, Warn, Critical }`,
  `Pressure::from_macos_level`, `pub fn pressure()`; native reads behind `#[cfg]`: Windows
  `CreateMemoryResourceNotification` once (kept in a `OnceLock`) and
  `QueryMemoryResourceNotification` per read; macOS `kern.memorystatus_vm_pressure_level`; Linux
  `NotSupported`. `Memory` is unchanged.
- `crates/ralphy-machine/src/volumes.rs` (new) — `Volume { mount, total, free }`,
  `Volumes { volumes, unreadable }`, `volumes::local()`; pure filters `volumes::linux::local_mounts`,
  `volumes::windows::{keeps_kind, keeps, mount}`, `volumes::macos::keeps`; native lists behind
  `#[cfg]`: `GetLogicalDriveStringsW` + `GetDriveTypeW` + `GetVolumeInformationW` +
  `GetDiskFreeSpaceExW`; `/proc/self/mountinfo` + `statvfs`; `getfsstat` (see Decisions).
- `crates/ralphy-machine/src/volumes/tests.rs` (new) — C1.5–C1.7 on the recorded lists.
- `crates/ralphy-machine/tests/fixtures/volumes/linux-mountinfo.txt` (new) — Ubuntu 20.04 rows
  (written from proc(5) shapes) and WSL rows taken from this machine's Ubuntu-22.04
  `/proc/self/mountinfo`, with the WSL root device renumbered to the Ubuntu root (8:2) so the
  file has one `/`.
- `crates/ralphy-machine/tests/fixtures/volumes/windows-drives.json` (new) — fixed C:/D:,
  removable, CD-ROM, read-only fixed, remote and a volume with no letter.
- `crates/ralphy-machine/tests/fixtures/volumes/macos-mntinfo.json` (new) — the mounts of an APFS
  startup disk (sealed `/`, VM, Preboot, Update, Data), devfs, autofs, smbfs, an SD card; flags
  from `sys/mount.h`.
- `crates/ralphy-machine/src/lib.rs` — `pub mod memory_state; pub mod volumes;`; re-exports
  `pressure`, `Pressure`, `Level`, `MemoryInputs`, `MemoryState`, `ShortOf`, `System`, `Volume`,
  `Volumes`.
- `crates/ralphy-machine/Cargo.toml` — `windows-sys` features `Win32_Storage_FileSystem` and
  `Win32_System_Memory`; `libc` from `cfg(target_os = "macos")` to `cfg(unix)` (Linux `statvfs`);
  description names volumes. `Cargo.lock` did not change.
- `crates/ralphy-machine/tests/probe.rs` — the one ignored test calls
  `probe_memory_state_on_this_machine` and `probe_local_volumes` (plain helpers that check and
  return lines; the test prints them). No new `#[ignore]`; `IGNORED_TESTS` stays 16.

## Gate results
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 17 passed, 1 skipped (the probe);
  no retry.
- `cargo clippy -p ralphy-machine --locked --all-targets -- -D warnings` (Windows): pass.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings`
  (`CARGO_TARGET_DIR=target/mac-clippy`): pass.
- `cargo-zigbuild clippy --target x86_64-unknown-linux-gnu -p ralphy-machine --all-targets`: pass.
- `xtask complexity --check --base main`: pass; no function of this stage at 7 or more.
- `typos crates/ralphy-machine`: pass. Largest file: `volumes.rs`, 349 lines.
- The verify script (gate --fast, macOS clippy, proofs) runs after the commit; its stamp is the
  record.

## Acceptance criteria audit
- [x] C1.1 `the_windows_memory_state_follows_its_table` — 8 rows.
- [x] C1.2 `the_linux_memory_state_follows_its_table` — 6 rows.
- [x] C1.3 `the_macos_memory_state_follows_the_pressure_level` — 3 rows.
- [x] C1.4 `a_level_is_left_five_points_below_its_limit` — both commit limits (90 % stays at 86 %,
  leaves at 84.9 %; 95 % stays at 91 %, leaves at 89.9 % to low), the physical limit, the Linux
  low limit, and a level held on commit does not hold physical memory.
- [x] C1.5 `the_linux_volume_filter_keeps_local_fixed_volumes` — `/` and `/home`; also an escaped
  mount point (`\040`).
- [x] C1.6 `the_windows_volume_filter_keeps_local_fixed_volumes` — `C:` and `D:`.
- [x] C1.7 `the_macos_volume_filter_keeps_local_fixed_volumes` — `/System/Volumes/Data`.
- [x] C1.8 `a_reading_with_no_total_has_no_memory_state` — `None` on all three systems.
- [x] C1.9 `fn probe_local_volumes` in `tests/probe.rs`.
- Each new test was seen red alone (mutations in the commit body).

## Deviations from plan
- Order: `volumes.rs` was written before `volumes/tests.rs`; each volume test was then seen red by
  one mutation that fails it alone.
- Native calls live in `memory.rs` and `volumes.rs` (inline `#[cfg]` modules), not in `sys/*`:
  `sys/*` is outside the file list.
- macOS lists mounts with `getfsstat`, not `getmntinfo` (Decisions).

## Decisions
- **The pressure signal is not a field of `Memory` or `Reading`.** Shape: `ralphy_machine::pressure()`
  and `MemoryInputs { system, memory, pressure }` built by `MemoryInputs::read(memory)`. Rejected: a
  new field on `Memory`/`Reading` — the daemon builds both as struct literals (its tests and the
  meter golden), so a field changes files outside this stage and the public shape it uses.
- **`MemoryInputs` names its system** (`System::THIS` at run time). Rejected: guessing the table
  from which parts the reading has — a macOS reading whose pressure read failed would fall into the
  Linux table.
- **Hysteresis is kept per resource on Windows**: a level is held only on the resource it was
  entered on. Rejected: holding by level alone — a machine short of commit, with 8 % physical
  memory free, would turn "short of physical memory" when commit falls.
- **Windows: an unreadable low-memory notification counts as not set**; commit and physical memory
  still decide.
- **Linux: swap is what is short** when there is swap and its free part is under the level's limit
  share of the swap total (10 % for low, 5 % for short); else physical memory.
- **macOS: the pressure level names physical memory** as what is short (stage 2's detail needs one).
- **Linux volumes: an allow list of disk file systems** (ext2/3/4, xfs, btrfs, zfs, f2fs, jfs,
  reiserfs, bcachefs, nilfs2), read-only dropped by mount or super options, one mount per device
  (a mount of the device's root is preferred, else the first), and mounts under `/mnt/wsl/` dropped
  (another WSL distribution's disks, such as Docker Desktop's). Rejected: a drop list — any new
  virtual file system would be warned about.
- **macOS: `getfsstat` into an owned buffer.** Rejected: `getmntinfo` — it returns a buffer the C
  library owns and reuses, so two threads that list at once overwrite each other.
- **macOS filter**: local, writable, not removable `apfs`/`hfs` volumes the Finder shows, plus
  `/System/Volumes/Data` (hidden, but it holds the startup disk's free space). The hidden VM,
  Preboot and Update volumes share that space and are left out.
- **Windows: the drive type is checked before `GetVolumeInformationW`**, so a network, removable or
  CD-ROM drive is never touched.
- **`Volumes.unreadable`** lists kept mounts whose space could not be read, so stage 2 can log each
  once (Swept: failure modes).

## Surprises / notes
- Manual verification, Windows 11 (this machine):
  ```
  MemoryInputs { system: Windows, memory: Memory { used: 30941745152, total: 34276052992, commit: Some((47141109760, 61119598592)), swap: None }, pressure: Ok(Normal) }
  MemoryState { level: Normal, short_of: None }
  one read of the pressure signal: Ok(Normal) in 400ns
  one list of the local volumes: 189.7µs
  Volume { mount: "C:", total: 1000096845824, free: 78265954304 }
  Volume { mount: "D:", total: 512108785664, free: 178994053120 }
  unreadable: []
  ```
- Manual verification, WSL Ubuntu-22.04 (built in WSL with a target dir in `/tmp`, removed after):
  ```
  MemoryInputs { system: Linux, memory: Memory { used: 6581665792, total: 16772653056, commit: None, swap: Some((5356015616, 8589934592)) }, pressure: Err(NotSupported) }
  MemoryState { level: Normal, short_of: None }
  one read of the pressure signal: Err(NotSupported) in 67ns
  one list of the local volumes: 1.435635ms
  Volume { mount: "/", total: 1081101176832, free: 751399526400 }
  unreadable: []
  ```
  This WSL has 116 Docker bind mounts of its root device under `/mnt/wsl/docker-desktop-bind-mounts`;
  the one-per-device rule and the `/mnt/wsl/` rule leave only `/`.
- WSL's `/` is a dynamic virtual disk of 1 TB: its free space is the virtual disk's, not the
  Windows drive that holds it. The Windows daemon's `C:` warning covers the real limit. Not changed
  here.
- macOS was checked by clippy only; the probe has not run on a Mac.

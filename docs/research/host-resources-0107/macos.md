# Host resources on macOS without root: what the OS gives for near zero cost

Scope: a "Resources" view per host (CPU, memory, disks, network, GPU, top
processes, services, listening ports), read by the Ralphy daemon as an
unprivileged, unsandboxed user process with no special entitlement. One target
Mac runs macOS 12. The existing plan stays: machine CPU through
`host_statistics64`, memory through `sysctl` (ADR-0105 D14). `sysinfo` stays
rejected (ADR-0088, ADR-0105).

**Nothing in this file is MEASURED.** No Mac was available. Every claim is
DOCUMENTED (Apple docs or Apple open source: XNU, `top`, `adv_cmds`,
`network_cmds`) or REPORTED (README, forum, third-party source). Cost figures
are estimates from the kind of call (one syscall, one IOKit registry walk, and
so on). Measure them on a Mac before an ADR depends on them.

XNU sources read: `main` branch, plus tag `xnu-8019.41.5` (macOS 12.0) where
the macOS 12 behavior matters.

## 0. The one rule that decides most items

DOCUMENTED, [xnu bsd/kern/proc_info.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/proc_info.c):
`proc_security_policy()` returns `EPERM` when `check_same_user` is set, the
caller's uid differs from the target's uid, and the caller does not hold
`PRIV_GLOBAL_PROC_INFO` (root has it).

| Call | Check |
| --- | --- |
| `proc_listpids` | none: every PID is listed |
| `proc_pidinfo` `PROC_PIDT_SHORTBSDINFO` (13) | none (pid, ppid, uid, status, 16-char name) |
| `proc_pidinfo` `PROC_PIDPATHINFO` (`proc_pidpath`) | none |
| `proc_pidinfo` `PROC_PIDCOALITIONINFO` | none |
| `proc_pidinfo` `PROC_PIDTASKINFO`, `PROC_PIDTASKALLINFO`, `PROC_PIDTBSDINFO` | same user or root |
| `proc_pid_rusage` | same user or root |
| `proc_pidinfo` `PROC_PIDLISTFDS`, `proc_pidfdinfo` (all flavors) | same user or root |

So, without root, the daemon gets CPU, memory and disk I/O for **the
processes of its own user** (IDE, browsers, builds, agents, containers'
helper processes), and only name/path/uid/ppid for root and other users.

DOCUMENTED: Apple's own tools do not do better without privilege.
`top` is installed setuid root (`INSTALL_MODE_FLAG = 04555`,
`INSTALL_OWNER = root`) and has the entitlement
`com.apple.system-task-ports.read`
([top.xcodeproj](https://github.com/apple-oss-distributions/top/blob/main/top.xcodeproj/project.pbxproj),
[top entitlements.plist](https://github.com/apple-oss-distributions/top/blob/main/entitlements.plist));
`libtop.c` gets task ports in bulk through
`processor_set_tasks_with_flavor`, which needs that privilege
([libtop.c](https://github.com/apple-oss-distributions/top/blob/main/libtop.c)).
`ps` is installed with mode 4755, owner root
([install-ps.sh](https://github.com/apple-oss-distributions/adv_cmds/blob/main/xcodescripts/install-ps.sh)),
with `com.apple.system-task-ports.read` too
([ps/entitlements.plist](https://github.com/apple-oss-distributions/adv_cmds/blob/main/ps/entitlements.plist)).
REPORTED: btop recommends a setuid build on macOS "to see information for non
user owned processes" ([btop README](https://github.com/aristocratos/btop/blob/main/README.md)).
REPORTED (common knowledge, not verified in a source): Activity Monitor reads
through `sysmond`, a root daemon, over a private XPC interface.

**The way around it: resource coalitions (see item 5).**

## 1. Listening ports with the owning PID, without root

Earlier claim: "`proc_pidfdinfo` per process is expensive and fails for other
users." The second half is true (section 0). **But there is a better
interface that I did not consider: the `pcblist_n` sysctls.**

- DOCUMENTED: `net.inet.tcp.pcblist_n` and `net.inet.udp.pcblist_n` are
  `CTLFLAG_RD`, and `tcp_pcblist_n` calls `get_pcblist_n` with no privilege or
  entitlement check
  ([tcp_subr.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/netinet/tcp_subr.c)).
  `get_pcblist_n` has no credential filter either: it returns every socket
  that is not dead; the only `EPERM` is for a write
  ([in_pcblist.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/netinet/in_pcblist.c)).
- DOCUMENTED: each record carries `xsocket_n` with `so_last_pid`,
  `so_e_pid` (the delegated, "effective" pid) and `so_uid`, plus `xinpcb_n`
  (local/foreign address and port, IPv4 and IPv6) and `xtcpcb_n` (TCP state,
  so `LISTEN` is visible) (`sotoxsocket_n` in in_pcblist.c).
- DOCUMENTED: these fields exist in macOS 12 (`xnu-8019.41.5`
  [bsd/sys/socketvar.h](https://github.com/apple-oss-distributions/xnu/blob/xnu-8019.41.5/bsd/sys/socketvar.h)).
- DOCUMENTED: `netstat` reads `net.inet.tcp.pcblist_n` and walks the tagged
  records `xinpcb_n`, `xsocket_n`, `xsockbuf_n`, `xsockstat_n`, `xtcpcb_n`
  ([network_cmds netstat.tproj/inet.c](https://github.com/apple-oss-distributions/network_cmds/blob/main/netstat.tproj/inet.c)).
  REPORTED: `netstat -anv` prints `pid` and `epid` columns
  ([gist](https://gist.github.com/rollwagen/633279f480064c45820d8638010d36ef),
  [Stack Overflow mirror](https://dev.library.kiwix.org/content/stackoverflow_en_nopic_2021-08/a/30029855)).
  I did not find the print code in the `main` `inet.c`; the columns may be
  printed by another file. Not verified that it runs without `sudo`, but
  the kernel side has no check.
- Then the name: `proc_pidpath` / `PROC_PIDT_SHORTBSDINFO` work for any pid
  (section 0). So **port -> pid -> name/path works for every process,
  root's too, without root.**
- Limits (DOCUMENTED by the field names, meaning inferred):
  `so_last_pid` is the last process that did a socket operation, not "the
  owner". For a socket shared after `fork`, or one that `launchd` opened for a
  socket-activated job, the pid can be the parent or `launchd` (pid 1). Show
  `e_pid` when it is set. Good enough for "who holds port 3000".
- Private API risk: `xsocket_n`, `xinpcb_n`, `xtcpcb_n`, `data_stats` are
  under `#ifdef PRIVATE` in the XNU headers; they are not in the SDK. The
  daemon must declare them itself (as `netstat`, which ships in the OS, does
  from the same source). The record format is tagged (`xgn_kind`,
  `xgn_len`), so a reader can skip unknown kinds and check lengths; the risk
  is a layout change inside one kind. Low to moderate.
- Not in the `libc` crate: `xsocket_n` and the other `_n` structs (checked in
  `libc 0.2.191`). `sysctlbyname` is there.
- `lsof -i` without root: REPORTED to list only the caller's processes; it is
  built on `proc_pidfdinfo`, which is same-user only (section 0). Not a
  better source.
- Cost estimate: one `sysctlbyname` for TCP and one for UDP; the buffer is
  about 0.5 to 1 KB per socket. A few hundred sockets: well under 1 ms.
  **Cheap.**

## 2. Per-process network bytes without root

Earlier claim: "needs the private NetworkStatistics framework; expensive or out
of scope." Two findings change it.

**2a. `pcblist_n` already carries per-socket byte counters.** DOCUMENTED:
`sbtoxsockstat_n` copies `so_tc_stats[i].rxbytes/txbytes` (per traffic class)
into `xsockstat_n` for every socket
([in_pcblist.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/netinet/in_pcblist.c)).
So the same sysctl as item 1 gives, without root, bytes per live socket with
its pid. Summing by `e_pid`/`last_pid` gives per-process rates (delta of two
samples). Limit: a socket that closed between two samples is lost, so short
connections are under-counted. For "which process uses my uplink" (long
downloads, sync, Docker pulls) this is enough. **Cheap**, same cost as item 1.

**2b. The `com.apple.network.statistics` kernel control (what `nettop` and
the NetworkStatistics framework use).** DOCUMENTED
([ntstat.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/net/ntstat.c)):

- The kernel control is registered without `CTL_FLAG_PRIVILEGED`, and the
  connect callback (`nstat_client_connect`) has no privilege check.
- `nstat_privcheck` defaults to **0 on macOS** (1 on other targets); sysctl
  `net.statistics_privcheck`.
- `ADD_ALL_SRCS` checks `PRIV_NET_PRIVILEGED_NETWORK_STATISTICS` only when
  `nstat_privcheck != 0` or the provider is `UDP_SUBFLOW` or `CONN_USERLAND`.
  So kernel TCP and UDP flows can be watched without root on macOS. The
  system-info subscription and some extensions always need the privilege.
- Per source it reports rx/tx packets and bytes, split by cellular/Wi-Fi/wired,
  RTT, and `pid`, `epid`, `pname`, UUIDs. Counts are kept after a flow closes
  (the client gets a final count), so this is exact where 2a is not.
- REPORTED: `nettop` runs without `sudo`
  ([wiretop on PyPI](https://pypi.org/project/wiretop/)); `nettop` is reported
  to use high CPU, up to 95 %
  ([Apple forum 757294](https://developer.apple.com/forums/thread/757294)); an
  Apple DTS engineer calls `nettop` "the obvious choice" and names no public
  API for this.
- Private API risk: **high**. The message format lives in the private
  `ntstat.h` and has changed between releases; Apple can turn on
  `nstat_privcheck` for macOS at any time. Parsing `nettop -P -L 1 -x` output
  instead moves the risk to a text format and costs a process spawn per sample.
- Verdict: 2a is the 80/20 answer. 2b is moderate cost, high risk; later work
  only if 2a proves too coarse.

Public alternative: none. `proc_pid_rusage` has no network field
(DOCUMENTED, `rusage_info_v*` in
[proc_info.h / resource.h](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/resource.h)).
A coalition (item 5) has no network field either.

## 3. GPU utilization and memory without root

- DOCUMENTED (public IOKit calls, undocumented property names): every GPU
  driver publishes an `IOAccelerator` service with a `PerformanceStatistics`
  dictionary. REPORTED by the Stats source
  ([exelban/stats Modules/GPU/reader.swift](https://github.com/exelban/stats/blob/master/Modules/GPU/reader.swift)):
  keys `Device Utilization %` (fallback `GPU Activity(%)`),
  `Renderer Utilization %`, `Tiler Utilization %`, `In use system memory`;
  the memory limit on Apple Silicon from `sysctl iogpu.wired_limit_mb`.
  Works for Intel (0x8086), AMD (0x1002), NVIDIA (by IOClass) and Apple `agx`.
  Reading the IORegistry needs no privilege (`ioreg` runs as any user).
- REPORTED (same file): Stats reads **per-process GPU time** by walking the
  children of `IOAccelerator` (one user client per process that opened the
  GPU, tagged with the creator pid). Undocumented, but public IOKit calls.
- Apple Silicon only, frequency and power: REPORTED, `macmon` is "sudoless"
  and reads the private `IOReport` library
  ([macmon readme](https://github.com/vladkens/macmon/blob/main/readme.md));
  the same readme says macOS 27 "broke the CPU/ANE power source that macmon
  previously used without root", and that `powermetrics` reads named energy
  channels through the private entitlement
  `com.apple.private.pmgr.nrg.reporting`. REPORTED: `powermetrics` needs
  `sudo` (its man page; asitop and macmon state it).
- Coalitions (item 5) also give `gpu_time` per coalition, unprivileged.
- Intel vs Apple Silicon: utilization % and memory come from the same keys on
  both; Apple Silicon has unified memory, so "GPU memory" is system memory in
  use by the GPU, not VRAM.
- Cost estimate: one `IOServiceGetMatchingServices` plus one
  `IORegistryEntryCreateCFProperty` per GPU (1 or 2 GPUs): sub-millisecond to
  a few ms. **Cheap.** IOReport: moderate cost, high risk; skip.
- Bindings: IOKit and CoreFoundation are not in `libc`. Options: `io-kit-sys`
  - `core-foundation-sys` (small, raw FFI), or `objc2-io-kit` +
  `objc2-core-foundation` (the lockfile already has `objc2-core-foundation`
  through `ralphy-tray`).

## 4. Disks

- Per disk, machine-wide: DOCUMENTED, `IOBlockStorageDriver` publishes a
  `Statistics` dictionary (`Bytes (Read)`, `Bytes (Write)`, `Operations
  (Read)`, `Operations (Write)`, `Total Time (Read)`, `Total Time (Write)`;
  keys in the public header `IOKit/storage/IOBlockStorageDriver.h`). Apple's
  `top` reads it this way (`libtop_p_disks_sample`, `IOServiceMatching("IOBlockStorageDriver")`
  in [libtop.c](https://github.com/apple-oss-distributions/top/blob/main/libtop.c)).
  No privilege. Map to a BSD name (`disk0`) through the child `IOMedia`.
  **Cheap** (one registry walk, a few drivers).
- Space per volume: `statfs`/`getmntinfo` (in `libc`). **Cheap.**
- Per process: `proc_pid_rusage` gives `ri_diskio_bytesread` /
  `ri_diskio_byteswritten` (`rusage_info_v2`, macOS 10.10+; `libc` has
  `rusage_info_v2`..`v4`) but **same user or root only** (section 0). For
  root's processes, use coalitions (item 5): `bytesread`, `byteswritten`,
  plus logical write counters, unprivileged.

## 5. Per-process CPU and memory for every process

- Own user's processes: `proc_listpids` + `proc_pidinfo(PROC_PIDTASKINFO)`
  (`pti_total_user`, `pti_total_system`, `pti_resident_size`) or
  `proc_pid_rusage` (`ri_phys_footprint`, which is what Activity Monitor calls
  "Memory"). All in `libc`. **Cheap**: two syscalls per process; 500
  processes is about 1000 syscalls, low single-digit ms (estimate).
- Root's and other users' processes: these calls return `EPERM`
  (section 0). `task_for_pid` is restricted to debuggers (DOCUMENTED by an
  Apple DTS engineer: "so tightly restricted that it's only useful for
  development tools", [forum 769021](https://developer.apple.com/forums/thread/769021)).
- **New approach: resource coalitions.** DOCUMENTED:
  - `PROC_PIDCOALITIONINFO` has no same-user check (section 0), so the
    coalition id of every process is readable.
  - The `coalition_info` syscall, flavor `COALITION_INFO_RESOURCE_USAGE`,
    has no privilege check; the source has the comment
    `/* TODO: priv check? EPERM or ESRCH? */`
    ([sys_coalition.c, main](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/sys_coalition.c)
    and [macOS 12 `xnu-8019.41.5`](https://github.com/apple-oss-distributions/xnu/blob/xnu-8019.41.5/bsd/kern/sys_coalition.c)).
    The user-space wrapper is `coalition_info_resource_usage(cid, &cru, sz)`
    ([bsd/sys/coalition.h](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/coalition.h)).
    The kernel copies `MIN(bufsize, sizeof(cru))`, so a caller that asks for
    the macOS 12 prefix of the struct works on newer kernels.
  - `struct coalition_resource_usage` (not under `PRIVATE` in
    [osfmk/mach/coalition.h](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/mach/coalition.h)):
    `cpu_time`, `bytesread`, `byteswritten`, `gpu_time`, `energy`,
    `interrupt_wakeups`, logical writes, `cpu_instructions`, `cpu_cycles`
    (macOS 12 has these 29 fields, up to `pm_writes`); newer kernels add
    `phys_footprint` (sum of the members' footprint), `swapins`,
    `gpu_energy_nj`, ANE time.
  - The `kern.coalitions*` sysctls that list coalitions are
    `DEVELOPMENT || DEBUG` only, so the list of coalitions comes from walking
    the pids.
  - A coalition groups an app or a launchd job with the processes it
    launched (XPC services, helpers). REPORTED/inferred, not verified: this is
    the grouping Activity Monitor uses for "Energy" and "app" totals. So the
    unit is "a service or an app", not "a process". For the view this is
    what the user wants for root daemons ("`mds` is eating the CPU").
  - Private API risk: moderate. `COALITION_INFO_RESOURCE_USAGE` and
    `PROC_PIDCOALITIONINFO` are `PRIVATE` constants; the call is a private
    libsystem wrapper. A missing privilege check marked `TODO` could be closed
    in a later release. Neither is in the `libc` crate: declare
    `coalition_info_resource_usage` with `extern "C"` and the struct prefix.
  - Cost estimate: one `proc_pidinfo` per pid plus one syscall per distinct
    coalition (tens to low hundreds). **Cheap.**
- Memory of a root process without root: no per-process source found.
  Coalition `phys_footprint` is newer than macOS 12 (not in the `xnu-8019`
  field list). On macOS 12, root processes show name and path only.

## 6. Services: PID -> launchd label

- `launchctl list` (no root): REPORTED to list only the caller's domain
  (pid, last exit status, label). DOCUMENTED: `launchctl procinfo <pid>`
  "requires root privileges"
  ([launchctl(1)](https://leancrew.com/all-this/man/man1/launchctl.html)).
  `launchctl print system`: the man page does not say it needs root; REPORTED
  sources disagree. Not verified. All of these are text formats that Apple
  marks as not stable for parsing, and each costs a process spawn.
- `PROC_PIDT_SHORTBSDINFO` gives ppid; a launchd job has ppid 1. That says
  "is a launchd job", not which label.
- `responsibility_get_pid_responsible_for_pid`: private libsystem function;
  REPORTED to give the "responsible" app pid (what Activity Monitor uses to
  group helpers). Not checked in source. Gives a pid, not a label.
- Coalition (item 5): one coalition per app or job, readable without root;
  the coalition's leader pid plus `proc_pidpath` names the service. This is
  the best unprivileged grouping found. The label string itself needs
  `launchctl` text or the private XPC `launch` interface.
- Verdict: name services by path of the coalition leader (cheap); the exact
  launchd label for system daemons is expensive (spawn + unstable text) or
  needs root.

## 7. Events instead of polling

- Memory pressure, read: DOCUMENTED, `kern.memorystatus_vm_pressure_level`
  has a privilege check only on non-macOS targets (`#if !XNU_TARGET_OS_OSX`);
  on macOS any process reads it. It is `CTLFLAG_MASKED` in release kernels:
  hidden from `sysctl -a`, readable by name. Values are the
  `NOTE_MEMORYSTATUS_PRESSURE_*` levels (normal, warn, critical)
  ([kern_memorystatus_notify.c](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_memorystatus_notify.c)).
  `kern.memorystatus_level` (percent of memory available, what the
  `memory_pressure` tool prints) is REPORTED.
- Memory pressure, events: DOCUMENTED, `EVFILT_MEMORYSTATUS` knotes register
  without a privilege check (same file); the public form is
  `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE` in libdispatch (Apple docs). With
  `kevent` directly the constants are not in the `libc` crate
  (`EVFILT_MEMORYSTATUS`, `NOTE_MEMORYSTATUS_*` absent in `libc 0.2.191`);
  `dispatch2` is already in the lockfile.
- Thermal: `ProcessInfo.thermalState` and its notification are public (Apple
  docs, macOS 10.10.3+); the Darwin notification
  `com.apple.system.thermalpressurelevel` via `notify_register_*`
  (libnotify, not in `libc`). REPORTED.
- Value for the view: an event lets the daemon push "memory pressure: warn"
  to the ADE (or a notification) with zero polling while nobody watches.
  **Cheap.**

## 8. Already planned, for completeness

- Machine CPU total and per core: `host_statistics64` and
  `host_processor_info(PROCESSOR_CPU_LOAD_INFO)` (both in `libc`; the second
  returns memory that must be freed with `vm_deallocate`). **Cheap.**
- Memory: `host_statistics64(HOST_VM_INFO64)`, `hw.memsize`, `vm.swapusage`
  (`xsw_usage` in `libc`). **Cheap.**
- Network per interface: `sysctl NET_RT_IFLIST2` -> `if_msghdr2` /
  `if_data64` (64-bit counters, in `libc`); `getifaddrs` gives 32-bit
  counters that wrap. `top` uses `NET_RT_IFLIST2` (libtop.c). **Cheap.**

## Binding summary

| Need | `libc` crate | Extra |
| --- | --- | --- |
| `proc_listpids`, `proc_pidinfo`, `proc_pid_rusage`, `proc_pidpath`, `proc_taskinfo`, `proc_bsdshortinfo`, `rusage_info_v2..v4` | yes | - |
| `host_statistics64`, `host_processor_info`, `vm_statistics64`, `xsw_usage`, `if_msghdr2`, `if_data64`, `sysctlbyname`, `kevent` | yes | - |
| `xsocket_n`, `xinpcb_n`, `xtcpcb_n`, `xsockstat_n` | no | own `#[repr(C)]` structs (PRIVATE in XNU) |
| `coalition_info_resource_usage`, `PROC_PIDCOALITIONINFO` | no | own `extern "C"` + struct prefix |
| `EVFILT_MEMORYSTATUS`, `NOTE_MEMORYSTATUS_*` | no | own constants, or `dispatch2` |
| IOKit (`IOServiceGetMatchingServices`, `IORegistryEntryCreateCFProperty`), CF dictionaries | no | `io-kit-sys` + `core-foundation-sys`, or `objc2-io-kit` (new: not in the lockfile) + `objc2-core-foundation` (in the lockfile via `ralphy-tray`) |
| ntstat kernel control, IOReport | no | private; skip |

## Result table

| Item | Best unprivileged approach | Min macOS | Cost estimate (not measured) | Privilege | Private-API risk | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| CPU total + per core | `host_statistics64`, `host_processor_info` | 10.x | 2 syscalls | none | none (public Mach) | cheap |
| Memory + pressure level | `host_statistics64(HOST_VM_INFO64)`, `vm.swapusage`, `kern.memorystatus_vm_pressure_level` | 10.9+ | 3 syscalls | none on macOS | low (masked sysctl) | cheap |
| Memory pressure events | `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE` or `EVFILT_MEMORYSTATUS` | 10.9 | 0 while idle | none | none (dispatch) / low (kevent) | cheap |
| Thermal state | `ProcessInfo.thermalState` / `notify` key | 10.10.3 | 0 while idle | none | none / low | cheap |
| Disk per device | IOKit `IOBlockStorageDriver` `Statistics` | 10.x | 1 registry walk | none | none (public header keys) | cheap |
| Network per interface | `sysctl NET_RT_IFLIST2` (`if_data64`) | 10.x | 1 sysctl | none | none | cheap |
| Listening ports -> pid -> name | `sysctl net.inet.{tcp,udp}.pcblist_n` (`so_last_pid`, `so_e_pid`) + `proc_pidpath` | 12 confirmed (fields in `xnu-8019`); older likely | 2 sysctls, < 1 ms | none | low-moderate (PRIVATE structs, tagged records) | cheap |
| Per-process network bytes | sum of `xsockstat_n` rx/tx per pid from the same `pcblist_n` read | 12 confirmed | same read as ports | none | low-moderate | cheap (misses closed sockets) |
| Per-process network, exact | `com.apple.network.statistics` kctl (nettop) | ? (privcheck 0 on macOS in `main`) | moderate; nettop reported up to 95 % CPU | none today | high | moderate, defer |
| GPU utilization + memory | IOKit `IOAccelerator` `PerformanceStatistics` | 10.x (Intel), 11+ (Apple Silicon) | 1 registry walk | none | low-moderate (undocumented keys) | cheap |
| GPU per process | `IOAccelerator` user-client children (Stats) or coalition `gpu_time` | 11+ | registry walk | none | moderate | moderate |
| GPU freq/power (Apple Silicon) | IOReport (macmon) | 12+ | moderate | none (broke on macOS 27 for CPU power) | high | expensive, skip |
| Per-process CPU/mem/disk, own user | `proc_pidinfo(PROC_PIDTASKINFO)`, `proc_pid_rusage` | 10.10 | 2 syscalls/process | none (same user) | none | cheap |
| Per-process CPU/mem/disk, root and other users | none per process; per coalition: `PROC_PIDCOALITIONINFO` + `coalition_info_resource_usage` (CPU, disk, GPU, energy; memory only on newer kernels) | 12 (fields confirmed) | 1 syscall/pid + 1/coalition | none (kernel has a `TODO: priv check`) | moderate | cheap per coalition; per process impossible without root |
| Services (pid -> label) | coalition leader + `proc_pidpath`; label via `launchctl` text | 10.x | spawn for labels | label of system jobs: root (`procinfo`) or unverified (`print system`) | moderate (text format) | cheap for grouping, expensive for exact label |

## MEASURED on a Mac (2026-12-20)

Probe: `.ralphy/spikes/host-resources-probe-macos/mac-probe.sh`, output in
`mac-probe.out` beside it. macOS 12.7.6 (21H1320), Intel i5-5257U, 4 CPUs,
8 GB, about 490 processes, run as uid 501 with no sudo.

- `netstat -anv` prints `pid` for every listening socket, root's included
  (port 22 -> pid 1). A socket that launchd opens for an on-demand job
  shows launchd (pid 1), not the job. `lsof` without sudo lists only the
  user's own sockets (no port 22 row).
- `sysctl net.inet.tcp.pcblist_n`: read in 0.052 ms (13 KB).
- `launchctl print system` works without root (380 services);
  `launchctl procinfo` needs root.
- `proc_pidinfo(PROC_PIDTASKINFO)` and `proc_pid_rusage` fail for 218 of
  491 processes (other users and root). `PROC_PIDCOALITIONINFO` works for
  all 491. 407 distinct coalitions, so the grouping is close to one per
  process or job.
- `coalition_info_resource_usage`: all 407 coalitions read in 3.49 ms with
  no privilege, with CPU time, bytes read and written and GPU time for root
  daemons (bluetoothd, logd, launchd). Per-pid walk 4.05 ms.
- `kern.memorystatus_vm_pressure_level` = 1 (normal), readable without
  root.
- IOKit `IntelAccelerator` `PerformanceStatistics` has "Device Utilization
  %" and `inUseSysMemoryBytes` without root.
- IOKit `IOBlockStorageDriver` `Statistics` has bytes, operations and
  "Total Time" for read and write without root.
- `top` (04555) and `ps` (04755) are setuid root: confirmed.

Not measured: `EVFILT_MEMORYSTATUS` registration, `responsibility_get_pid_responsible_for_pid`, Apple Silicon.

## GPU crates checked on 2026-12-20 (crates.io)

- `nvml-wrapper` 0.13.0 (MIT or Apache-2.0): a safe wrapper of NVIDIA's
  NVML for Linux and Windows. REPORTED (its README): it loads the NVML
  library at run time, so a machine with no NVIDIA driver gets an error
  from `Nvml::init`, not a failed start.
- `macmon` 0.12.3 (MIT): CPU and GPU power, temperature and memory with no
  sudo, through IOReport, **Apple Silicon only**; the library sits behind
  the default `app` feature, which pulls a TUI. It does not cover an Intel
  Mac, and IOReport is the fragile path (section 3).
- `libdrm_amdgpu_sys` 0.9.0 (MIT): libdrm bindings for AMD on Linux, with a
  `dynamic_loading` feature. The sysfs files (`gpu_busy_percent`,
  `mem_info_vram_used`) give the same totals with no crate.
- `all-smi` 0.30.0: a CLI that covers many vendors; its library pulls a
  web server and an SSH client, and needs Rust 1.97.
- No crate reads `IOAccelerator` `PerformanceStatistics`; it is one IOKit
  registry read, the same code the disk statistics need.

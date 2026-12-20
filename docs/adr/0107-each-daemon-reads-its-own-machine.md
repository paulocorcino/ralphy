# Each daemon reads its own machine, and the ADE shows it in the host header

Status: proposed
Kind: structural
Protects: observability and cost, operability; constraints portability, security

Amends ADR-0105 (D14: the machine part moves here, is read always, and
its CPU number changes on Windows; D13: its peer subscription becomes the
shared one of D10 here), ADR-0085 (D10, D11, D13, D14: two sources about a
machine, their action and their Telegram message), ADR-0082 (one more
**socket channel** kind, `machine`), ADR-0083 (D10: its memory trigger
reads the memory state of D9 here) and ADR-0088 (D6: its observer sampler
serves other readers).

Revised 2026-12-20 after three reviews (architecture, reuse, risk): the
console of a process comes from the process registry, the sampler and the
peer subscription are shared, the memory state is one definition, the
disk warning has a gap and a filter, and the detached window is a live
page.

## Context

The operator runs out of memory or disk on a machine from time to time,
and has to watch the load of the machine by hand. On a peer on another
machine (ADR-0067) the operator sees nothing at all. The operator asked
for something close to the Performance tab of Windows Task Manager or to
macOS Activity Monitor, for daily use: CPU, memory, disks, network, GPU,
what uses them, and which program holds a port. It is not meant to
replace a specialist monitoring product.

Ralphy already reads part of this, and plans more:

- The **process registry** (ADR-0088, built) is the one owner of "which
  processes belong to which console". It reads process facts through
  `ralphy_proc_util::container` and samples only while an observer asks
  (`process_registry/observers.rs`).
- ADR-0105 D14 plans the CPU and memory of a daemon's machine for the
  Containers view (issue #1430, not built), and ADR-0105 D13 a peer
  subscription that a daemon holds while one of its pages needs it.
  ADR-0088 D8 plans the same kind of subscription for a peer's process
  view. None of the three is built.
- ADR-0083 (proposed) plans a memory trigger with the same input: is
  memory short on this machine.

Measured on 2026-12-20 as a normal user, with no administrator or root
right ([docs/research/host-resources-0107/](../research/host-resources-0107/),
one file per system, each claim labeled measured, documented or
reported):

- **Windows 11** build 26300 (12 logical CPUs, about 520 processes): CPU,
  memory, disks and ports read in well under 1 ms each; the network table
  (`GetIfTable2`) about 2 ms; PDH "GPU Engine" (780 instances) 0.6 ms of
  wall time; the process table
  (`NtQuerySystemInformation(SystemProcessInformation)`) 6.4–7 ms. The
  first PDH query of a process costs about 0.5 s. Under the same load,
  PDH "% Processor Utility" read 48 % and `GetSystemTimes` 36 %. The bytes
  a process sends on the network, and its disk-only I/O, need an ETW
  session, which a normal user cannot start (`StartTraceW` returns access
  denied). On Windows the memory that runs out first is usually commit,
  not physical memory.
- **Linux** (WSL2 Ubuntu 22.04, kernel 6.18, 85 processes): `/proc` and
  `/sys` give CPU, memory, disks and network; a walk of `/proc/*/stat`
  took 1.4 ms. A `sock_diag` dump (0.9 ms) gives each listening socket
  with its cgroup for every user (kernel 5.8 or later); the PID of
  another user's socket needs root. NVML, loaded at run time, read an
  NVIDIA GPU in 0.5 ms. The Ubuntu 20.04 peer is documented, not
  measured, as kernel 5.4 with cgroup v1.
- **macOS 12.7.6** (Intel, 4 CPUs, about 490 processes):
  `net.inet.tcp.pcblist_n` gives every socket with its PID, root's
  included, in 0.05 ms. `proc_pidinfo` fails for 218 of 491 processes
  (other users and root). IOKit gives the disks (`IOBlockStorageDriver`)
  and the GPU (`IOAccelerator`) with no privilege.
- **GPU crates** (crates.io, 2026-12-20): `nvml-wrapper` (MIT or
  Apache-2.0) covers NVIDIA on Linux and Windows and loads the driver
  library at run time. `macmon` covers Apple Silicon only. AMD on Linux
  is two sysfs files. No crate reads `IOAccelerator`; it is the same IOKit
  read the disks need. Intel GPUs on Linux need `CAP_PERFMON`.

## Decision

### What is read, and who owns it

**D1. Each daemon reads only the machine it runs on.** The machine of a
WSL peer is the WSL virtual machine, and its header says "WSL virtual
machine"; on the Windows host the same virtual machine is one consumer
(`vmmem`). A peer that is not connected shows "Disconnected", never its
last numbers. A machine with no Ralphy daemon is not shown. Two daemons
of a **shared host** each read and show the same machine.

**D2. A leaf crate, `ralphy-machine`, reads the facts of the whole
machine:** CPU, memory, the memory state (D9), disks, network interfaces,
GPUs and the listening TCP sockets. It returns typed values and holds no
timer, no socket and no knowledge of a console, a container or a daemon.
It may use `ralphy-proc-util`; only `ralphy-daemon` uses it.

**D3. The process table has one reader per platform, in
`ralphy-proc-util`.** The process registry, the Top consumers list and
`ralphy-proc-util::container` read processes through it; today's walks
in `lib.rs` and `container/facts.rs` become callers of it. No crate uses
`sysinfo`.

**D4. The console of a process comes from the process registry.** The
registry answers "which console holds this process" by its rows, matched
by PID and start time. Ralphy never works it out from a parent PID. The
engine container of a process comes from its cgroup (Linux and WSL) and
the container's name from the Containers module when it has an engine
open; otherwise the row shows the container id.

**D5. Every reader is a native call, with no privilege and no spawned
process, and a bound on its time.** A value that the system does not let
a normal user read is unknown, shown as "—" with a tooltip that says why,
never as 0. A read that can block (free space of a network volume, the
first PDH query, NVML start) runs off the sampler's thread with a time
limit; past it, the value is unknown for that read. The sources:

| Fact | Windows | Linux | macOS |
| --- | --- | --- | --- |
| CPU, total and per core | PDH "% Processor Utility" by English name (`PdhAddEnglishCounterW`); `GetSystemTimes` if PDH fails | `/proc/stat` | `host_statistics64`, `host_processor_info` |
| Memory | `GlobalMemoryStatusEx`, `GetPerformanceInfo` (commit) | `/proc/meminfo` | `host_statistics64`, `vm.swapusage` |
| Disks: busy %, bytes, free space | `IOCTL_DISK_PERFORMANCE`, `GetDiskFreeSpaceExW` | `/proc/diskstats`, `statvfs` | IOKit `IOBlockStorageDriver`, `statfs` |
| Network per interface | `GetIfEntry2` | `/proc/net/dev` | `NET_RT_IFLIST2` |
| GPU: busy %, memory | PDH "GPU Engine", "GPU Adapter Memory" | NVIDIA: `nvml-wrapper`; AMD: sysfs | IOKit `IOAccelerator` |
| Listening TCP sockets | `GetExtendedTcpTable` | `sock_diag` with the cgroup id | `net.inet.tcp.pcblist_n` |
| Memory state | `CreateMemoryResourceNotification` and commit | available memory and free swap | `kern.memorystatus_vm_pressure_level` |

A private macOS interface (`pcblist_n` records) is read with a check of
each record's length; a symbol that may go away is looked up at run time,
never linked. An Intel GPU on Linux is not shown. GPU temperature is not
shown.

**D6. CPU matches the system's own tool.** Windows shows PDH "% Processor
Utility", the number of Task Manager; Linux and macOS show time spent, as
`top` and Activity Monitor do. The total is capped at 100 %. Per-process
CPU is a share of the whole machine.

### When it is read

**D7. CPU and memory are read every 5 s, always, and kept for 24 hours
in memory.** The last hour at one point per 5 s (720 points) and the last
24 hours at one point per minute, with the mean and the peak of the
minute (1,440 points). Less than 100 KB per daemon, nothing on disk; a
daemon restart loses it. The 1 h and 24 h ranges exist for CPU and memory
only. The history is sent once when a view that draws it opens, not with
each meter.

**D8. Everything else is read only while someone watches it,** through
the registry's observer sampler made general (ADR-0088 D6): each reader
asks for its metric and its interval, and one sampler runs the union. The
reads follow what is on screen:

| On screen | Read | Every |
| --- | --- | --- |
| Header meter | CPU, memory (from D7) | 5 s |
| Load summary | the fullest disk, network, GPU | 5 s |
| Performance, the item in the large chart | that item | 1 s |
| Performance, the other items | their totals | 5 s |
| Top consumers | the process table | 5 s |
| Ports | the listening sockets | on open, then 10 s |

With no viewer, the daemon spends under 0.01 % of one core. With the
expanded view on Top consumers, the estimate from the research is about
0.25 % of one core on the Windows machine above; slices 1 and 4 measure
it.

**D9. One memory state per machine: normal, low, or short.** Windows:
low when `CreateMemoryResourceNotification` signals low memory or commit
passes 90 % of its limit. Linux: low when available memory and free swap
fall under 10 % of memory; PSI is a second signal only (ADR-0083 D10).
macOS: low at the system's warn level, short at its critical level. The
state enters "low" above one limit and leaves below a lower one. The
warning of D12 and the memory trigger of ADR-0083 read this one state.

### How it travels

**D10. One shared peer subscription.** A daemon holds, for each peer and
each kind (`machine`, `containers`, the remote process observer of
ADR-0088 D8), one subscription on the peer link while at least one local
reader holds it, counted by reader, and drops it 30 s after the last. It
is built once, by the first of this ADR's slice 1 and ADR-0105's peer
slice. A meter never wakes a sleeping peer. A peer whose protocol version
does not know `machine` shows no meter.

**D11. The `machine` socket channel** (a new kind of ADR-0082) has two
levels. `meter`: CPU and memory of every daemon of the **local fleet**,
opened by every visible page. `detail`: the rest of one daemon, at the
rhythm of D8, opened by the load summary, the Resources tab or its
detached window, and closed when the last of them closes. A console token
and the MCP tools cannot open it (as ADR-0105 D12 for containers). The
Containers view's host header reads `meter`; its own **load samples** are
of engine containers only.

### Warnings

**D12. Short memory and a nearly full disk open an attention request,**
even with no page open.

- Memory: the state of D9 is "short" for 30 s; the request ends when the
  state is back to "normal".
- Disk: free space read every 60 s, on local fixed volumes only (no
  network, removable, read-only, snap, `squashfs`, `tmpfs` or system
  volume; in WSL no `/mnt/*` drive of Windows). The request opens under
  5 % **and** under 5 GB free, and ends above 10 % or above 10 GB.
- Each is a live source and cannot be dismissed (ADR-0085 D12). Its only
  action opens the Resources tab of that machine.
- Its Telegram message, sent by the rule of ADR-0085 D14 (two minutes
  after it opens, if still open and the operator is not present), names
  the machine and the resource, never a process.
- There is no CPU warning: a busy CPU during a build is normal.

### Security

**D13. No command line and no environment of a process is read or
shown.** They often hold secrets. The view shows the process name, the
executable path, the PID, the owning user, the console or container, the
ports and the numbers. A process name and path come from any local user
and are shown as text, never as markup. The view has no action on any
process. ADR-0072 D1 holds: the session could already run any command,
so the view gives the operator nothing new to do.

### The ADE

**D14. The entry is a meter in the header of each machine in the
Projects tree:** two bars, CPU and memory. A daemon with no project and
no peer still shows its header. A click opens the **load summary**, a
panel under the header: CPU, memory, the fullest disk (full % and free
space), network up and down, GPU, and "Expand". Expand opens a canvas tab
"Resources · machine", one per machine, with items on the left, a large
chart on the right (60 s, 5 min; 1 h and 24 h for CPU and memory) and the
sub-tabs Performance, Top consumers and Ports. The tab can detach into a
window of its own, with its own page and socket, the way a **detached
fence** does (ADR-0051), to watch a build on a second screen. There is
no rail icon. Charts use uPlot (ADR-0106).

**D15. Top consumers is one flat table** of the 10 heaviest by CPU,
memory or I/O, with a "Belongs to" column (D4): a console, an engine
container, or "—". On Windows the I/O column is all I/O of the process
(files, network and devices) and is labeled "I/O"; a GPU column exists
only on Windows. On macOS a process of another user or of root shows "—"
for what the system does not let a user read.

**D16. Ports lists listening TCP sockets only,** with the address it
listens on (this machine only, or the whole network) and "Belongs to" by
D4. "Open" follows ADR-0105 D19: a link for a loopback port when the
browser runs on the same machine; otherwise "Copy address", until
ADR-0090 `port.preview` serves a peer.

## Consequences

- Issue #1430 consumes `meter` and builds no machine reader; its text and
  epic #1426 change before it is built. ARCHITECTURE §4, §5 and §7 change
  in the same commit as this ADR.
- Three pieces are shared, so the first slice that needs each one builds
  it: the process reader (D3), the general observer sampler (D8) and the
  peer subscription (D10). This makes slice 1 larger than a reader alone.
- macOS needs `objc2-io-kit` (new, of the `objc2` family that
  `ralphy-tray` already brings); Linux and Windows need `nvml-wrapper`
  for NVIDIA. The crate must use the `windows-sys` and `objc2` versions
  the workspace already has.
- What differs by platform shows as "—" with a tooltip: another user's
  I/O on Linux, root processes on macOS, the PID of a root socket on
  Linux, per-process GPU outside Windows, Intel GPUs on Linux.
- The daemon holds one always-running timer (D7) and two warning sources
  (D12) with no page open.

Slices, in order: (1) the crate with CPU, memory and the memory state;
the process reader; the general sampler; the shared peer subscription;
the history; `meter`; the header meter and the load summary with CPU and
memory; (2) the warnings; (3) the Resources tab with disks, network,
charts and the detached window; (4) Top consumers; (5) Ports; (6) GPU.

## Considered options

- **The `sysinfo` crate.** Rejected again (ADR-0088, ADR-0105): it reads
  no ports, no memory state and no GPU, so native code is needed anyway,
  and its Windows process walk (Toolhelp32) measured 11–12 ms against
  7 ms.
- **A module in `ralphy-proc-util`, as ADR-0105 D14 said.** Rejected: the
  adapters use that crate and would build IOKit, PDH and NVML bindings
  they never call.
- **A module in `ralphy-daemon`.** Rejected: the readers are three
  platform implementations with fixtures and probes of their own, and a
  leaf crate keeps them testable without the daemon.
- **The console of a process from its parent PIDs.** Rejected: the
  registry owns the fact, and a parent walk is wrong for a process that
  left its parent, an orphan, and a reused PID.
- **`GetSystemTimes` on Windows.** Rejected as the shown number: 12
  points under Task Manager with turbo on the measured build. It stays as
  the fallback.
- **Per-process network bytes.** Rejected for now: Windows needs an
  administrator ETW session, Linux needs eBPF or root, macOS only a
  private interface.
- **An HTTP route read every 5 s.** Rejected: each page would read on its
  own, and a peer could not tell when to stop.
- **One Resources tab for every machine, opened from a rail icon.**
  Rejected by the operator: the entry belongs in the header of each
  machine, and it saves a place in the rail.
- **History only while a page is open.** Rejected: after a slowdown the
  chart would start empty.
- **GPU on Windows only.** Rejected: NVIDIA on Linux is one crate, AMD on
  Linux two files, and macOS the IOKit read the disks already need.
- **The command line, masked.** Deferred: masking is not reliable.

## Open questions

These need the operator before the ADR is accepted:

- Whether Windows 11 Task Manager still shows "% Processor Utility" on
  build 26300 after KB5064081, measured side by side; if it shows time
  spent, D6 drops PDH for `GetSystemTimes`.
- Whether the detached window shows the whole tab or a compact view of
  four small charts and one large chart.

## Compliance

- D2, D3: not checked by code yet: a new case in
  `core_and_adapters_keep_their_dependency_edges`
  (`crates/xtask/tests/crate_dependencies.rs`) makes `ralphy-machine` a
  leaf crate used only by `ralphy-daemon`; slice 1 adds it.
- D3 (`sysinfo`): checked by `cargo deny` once `deny.toml` `[bans]`
  lists `sysinfo`; slice 1 adds the line.
- D4 (no parent-PID ownership): not checked by code: manual, reviewed in
  the PR.
- D5 (no spawned process): not checked by code yet: a ratchet that fails
  on `Command::new` in `crates/ralphy-machine/src` is the candidate.
- D11 (who may open `machine`): not checked by code: manual, reviewed in
  the PR.
- D13 (no command line or environment): not checked by code yet: a
  ratchet over `crates/ralphy-machine/src` for `cmdline`, `environ`,
  `KERN_PROCARGS2` and `ProcessCommandLineInformation` is the candidate.
- D1, D6, D7, D8, D9, D10, D12, D14, D15, D16: not checked by code: they
  are behavior, pinned by the tests of each slice.

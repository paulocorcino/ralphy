# Each daemon reads its own machine, and the ADE shows it in the host header

Status: proposed
Kind: structural
Protects: observability and cost, operability; constraints portability, security

Amends ADR-0105 (D14: the machine part moves here and is read always; D13
and D19: its peer subscription is the shared one of D11 here, and it
answers which container publishes a port), ADR-0085 (D10, D11, D13, D14:
two sources about a machine, their action and their Telegram message),
ADR-0082 (one more **socket channel** kind, `machine`), ADR-0083 (D10 as
changed on 2026-11-16: the memory trigger reads the **memory state** of D9
here and keeps its own limits) and ADR-0088 (D6: the observer sampler
leaves the registry and becomes a type; D8: the remote observer uses the
shared peer subscription; the registry answers which console holds a
process).

Changed 2026-12-20: D4 again names the operating system service of a
process, as the design review decided; the first text had lost it.

Revised 2026-12-20 after two rounds of review: architecture, reuse and
risk; then component boundaries, decomposition and deepening. The reports
are not in the repo; their findings are in this text.

## Context

The operator runs out of memory or disk on a machine from time to time,
and has to watch the load of the machine by hand. On a peer on another
machine (ADR-0067) the operator sees nothing at all. The operator asked
for something close to the Performance tab of Windows Task Manager or to
macOS Activity Monitor, for daily use: CPU, memory, disks, network, GPU,
what uses them, and which program holds a port. It is not meant to
replace a specialist monitoring product.

Ralphy already has part of this, in a first form:

- The **process registry** (ADR-0088, built) is the one owner of "which
  processes belong to which console". It reads each process by PID
  through `ralphy_proc_util::container`.
- Its observer sampler (`process_registry/observers.rs`) runs while an
  observer asks, at the smallest interval any observer asked for, with the
  union of their metrics. Its one user is the **console survey**.
- `PeerPollers` (`routes/ws_tree/peer_pollers.rs`, #1262) holds one
  subscription on a peer while at least one local reader needs it, and
  closes it when the last one leaves. It serves the file tree only.
- The process table is walked in three places (`ralphy-proc-util`
  `lib.rs`, `container/facts.rs`, `container/group.rs`), and a process's
  start time is read in two units: FILETIME ticks in `pid.rs` and Unix
  milliseconds in `container/facts.rs`. On macOS the registry has no start
  time.
- Not built: ADR-0105 (containers, its machine load in issue #1430, its
  peer subscription), the ADR-0088 D8 peer push, and ADR-0083's suspension,
  hibernation and memory trigger (only the console survey exists).

Measured on 2026-12-20 as a normal user, with no administrator or root
right ([docs/research/host-resources-0107/](../research/host-resources-0107/),
one file per system, each claim labeled measured, documented or
reported):

- **Windows 11** build 26300 (12 logical CPUs, about 520 processes): CPU,
  memory, disks and ports read in well under 1 ms each; the network table
  about 2 ms; PDH "GPU Engine" (780 instances) 0.6 ms of wall time; the
  process table (`NtQuerySystemInformation(SystemProcessInformation)`)
  6.4–7 ms. The first PDH query of a process costs about 0.5 s. PDH
  "% Processor Utility" reads above `GetSystemTimes` under turbo (48 %
  against 36 %), but Task Manager on this build (after KB5064081) shows
  time spent: in a side-by-side test it read 64 % and 55 % while
  `GetSystemTimes` read 64 % and 44–63 % and "% Processor Utility" never
  went under 63 %. The bytes a process sends on the network, and its disk-only I/O,
  need an ETW session, which a normal user cannot start (`StartTraceW`
  returns access denied). On Windows the memory that runs out first is
  usually commit, not physical memory.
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
last numbers. A machine with no Ralphy daemon is not shown.

**D2. A leaf crate, `ralphy-machine`, reads the facts of the whole
machine:** CPU, memory, disks, network interfaces, GPUs and the listening
TCP sockets, and it computes the **memory state** (D9) from a reading. It
holds no timer, no socket and no knowledge of a console, a container or a
daemon. It keeps the previous reading of each cumulative counter, so the
rule that turns two readings into a rate lives here once. It may use
`ralphy-proc-util`; only `ralphy-daemon` uses it.

**D3. The process table has one reader per platform, in a `process`
module of `ralphy-proc-util`, with one `StartTime` type.** It returns the
whole table in one call (`NtQuerySystemInformation` on Windows, `/proc`
on Linux, `proc_listallpids` on macOS) with each process's PID, parent,
start time, name, executable path, CPU time, memory and I/O counters.
`ProcessFacts` moves there and `container` re-exports it. The walks in
`lib.rs`, `container/facts.rs`, `container/group.rs` and the start time
in `pid.rs` become callers of it, so a PID and start time mean the same
thing everywhere. The registry and Top consumers read the same snapshot
of a tick. No crate uses `sysinfo`.

**D4. The console of a process comes from the process registry.** The
registry answers "which console holds this process" from its rows,
matched by PID and `StartTime`. Ralphy never works it out from a parent
PID. The engine container of a process comes from its cgroup (Linux and
WSL). The container that publishes a port comes from the Containers
module (ADR-0105), because on Windows and macOS the process that listens
is the engine's own (Docker Desktop's backend, `wslrelay`). Any other
process belongs to the operating system service that runs it, when there
is one: the Windows service of its PID, or of the socket for a port; the
systemd unit of its cgroup on Linux; its coalition on macOS. A console
wins over a container, and a container over a service.

**D5. Every reader is a native call, with no privilege and no spawned
process, and a bound on its time.** A value that the system does not let
a normal user read is unknown, shown as "—" with a tooltip that says why,
never as 0. A read that can block (free space of a network volume, the
first PDH query, NVML start) runs off the sampler's thread with a time
limit; past it, the value is unknown for that read. A vendor library
loaded at run time (NVML) is loaded from its system path only. The
sources:

| Fact | Windows | Linux | macOS |
| --- | --- | --- | --- |
| CPU, total and per core | `GetSystemTimes`; per core `NtQuerySystemInformation(SystemProcessorPerformanceInformation)` | `/proc/stat` | `host_statistics64`, `host_processor_info` |
| CPU name and physical cores | the registry value `ProcessorNameString`; `GetLogicalProcessorInformationEx` | `/proc/cpuinfo`; `thread_siblings_list` in `/sys` | `sysctl` `machdep.cpu.brand_string`, `hw.physicalcpu` |
| Memory | `GlobalMemoryStatusEx`, `GetPerformanceInfo` (commit) | `/proc/meminfo` | `host_statistics64`, `vm.swapusage` |
| Disks: busy %, bytes, free space | `IOCTL_DISK_PERFORMANCE`, `GetDiskFreeSpaceExW` | `/proc/diskstats`, `statvfs` | IOKit `IOBlockStorageDriver`, `statfs` |
| Network per interface | `GetIfTable2` once, then `GetIfEntry2` | `/proc/net/dev` | `NET_RT_IFLIST2` |
| GPU: busy %, memory | PDH "GPU Engine", "GPU Adapter Memory", by English name (`PdhAddEnglishCounterW`) | NVIDIA: `nvml-wrapper`; AMD: sysfs | IOKit `IOAccelerator` |
| TCP ports and their connections | `GetExtendedTcpTable` | `sock_diag` with the cgroup id | `net.inet.tcp.pcblist_n` |
| UDP ports | `GetExtendedUdpTable` | `/proc/net/udp`, `/proc/net/udp6` | `net.inet.udp.pcblist_n` |
| Program file of a process | `NtQuerySystemInformation(SystemProcessIdInformation)` | `/proc/<pid>/exe` | `proc_pidpath` |
| Service of a process | `EnumServicesStatusExW` (service PIDs); for a port `GetOwnerModuleFromTcpEntry` | the systemd unit in `/proc/<pid>/cgroup` | `proc_pidinfo` `PROC_PIDCOALITIONINFO` |
| Memory state inputs | `CreateMemoryResourceNotification`, commit and its limit | available memory, free swap | `kern.memorystatus_vm_pressure_level` |

A private macOS interface (`pcblist_n` records) is read with a check of
each record's length; a symbol that may go away is looked up at run time,
never linked. An Intel GPU on Linux is not shown. GPU temperature is not
shown.

**D6. CPU is time spent, as each system's own tool shows it:** Task
Manager on Windows, `top` on Linux, Activity Monitor on macOS. The total
is at most 100 %. Per-process CPU is a share of the whole machine.

*Amendment (2026-12-24).* The performance view also sends the busy share of
each logical processor, which the reader already takes with the total, and the
name and the cores of the CPU, read once each time a view opens. The daemon
keeps no history of them: the ADE draws a core over the 5 minutes the page
keeps. On Windows the shares are those of one processor group, at most 64. An
ARM Linux kernel gives no name. A peer of an older version sends neither, and
its page shows the total only.

### When it is read

**D7. CPU and memory are read every 5 s, always, and kept for 24 hours
in memory.** The last hour at one point per 5 s (720 points) and the last
24 hours at one point per minute, with the mean and the peak of the
minute (1,440 points). Less than 100 KB per daemon, nothing on disk; a
daemon restart loses it. The 1 h and 24 h ranges exist for CPU and memory
only. The history is sent once when a view that draws it opens.

**D8. One sampler type, one instance per owner, one interval per
metric.** The observer sampler leaves `process_registry` for a module of
its own in the daemon. A reader holds a metric at an interval; each
metric runs at the smallest interval held for it, not every metric at the
smallest interval held for any. The registry and the machine module each
own an instance; the containers load sampler of ADR-0105 stays its own,
because it waits on engine calls. The always-on read of D7 and the disk
read of D12 are permanent holds, so the machine module has one timer.
The reads follow what is on screen:

| On screen | Metric | Every |
| --- | --- | --- |
| Header meter | CPU, memory (the permanent hold) | 5 s |
| Load summary | disks, network, GPU totals | 5 s |
| Performance | CPU, memory, disks, network, GPU totals | 1 s |
| Top consumers | the process table | 5 s |
| Ports | the listening sockets | on open, then 10 s |

With no viewer, the daemon spends under 0.01 % of one core. With the
expanded view on Top consumers, the estimate from the research is about
0.25 % of one core on the Windows machine above; the slices that build
the view and Top consumers measure it.

**D9. One memory state per machine: a level (normal, low, short) and
what is short (physical memory, commit or swap).** `ralphy-machine`
computes it from a reading, as a pure function with a table of cases:

| System | low | short |
| --- | --- | --- |
| Windows | low-memory notification, or commit over 90 % of its limit | commit over 95 % of its limit, or available physical memory under 5 % |
| Linux | available memory and free swap under 10 % of memory | under 5 % |
| macOS | the system's warn level | the system's critical level |

A level is entered at its limit and left 5 points below it. PSI is not an
input (ADR-0083 D10: it reads zero while idle consoles fill memory). The
warning of D12 reads the state. The memory trigger of ADR-0083 reads the
same state and what is short, and keeps its own limits for when to act,
set from the console survey.

### How it travels

**D10. The `machine` socket channel** (a new kind of ADR-0082) has two
levels. `meter`: CPU and memory of every daemon of the **local fleet**;
one channel per page, read by every header that shows a meter (Projects
and Containers). `detail`: the rest of one daemon, opened with the view
on screen as its payload, and changed by a frame when the operator moves
between sub-tabs, as the tree channel does with its watch frames. A
console token and the MCP tools cannot open it (as ADR-0105 D12). The
page's subscription helper passes an open payload; today it always sends
`{}` (`wb-daemon-subscriptions.ts`).

**D11. One shared peer subscription, made from `PeerPollers`.** A daemon
holds, for each peer, kind and payload union, one subscription on the
peer link while at least one local reader holds it, and drops it 30 s
after the last. Its upstream payload is the union of the local holds'
payloads. Slice 1b of this ADR builds it in `peer/`, from the shape of
`PeerPollers`; the containers channel (#1436) and the ADR-0088 D8 remote
observer reuse it, and D8's lease renewed by a 30 s read gives way to
it. The file tree moves onto it later. It is the standing subscription
per peer that epic #1271 noted. A meter never wakes a sleeping peer. A
peer whose protocol version does not know `machine` shows no meter. It is
asked again every 30 s while a reader holds it, so its meter appears after an
update of that peer (amended 2026-12-31).

### Warnings

**D12. Short memory and a nearly full disk open an attention request,**
even with no page open.

- Memory: the state of D9 is "short" for 30 s; the request names what is
  short, and ends when the level is back to "normal".
- Disk: free space read every 60 s, on local fixed volumes only (no
  network, removable, read-only, snap, `squashfs`, `tmpfs` or system
  volume; in WSL no `/mnt/*` drive of Windows). The request opens under
  5 % **and** under 5 GB free, and ends above 10 % or above 10 GB.
- Each is a live source and cannot be dismissed (ADR-0085 D12). Its only
  action opens the Resources tab of that machine.
- Its Telegram message, sent by the rule of ADR-0085 D14 (two minutes
  after it opens, if still open and the operator is not present), names
  the machine and the resource, never a process. A peer's request
  reaches the main daemon by the join of ADR-0085 D10.
- There is no CPU warning: a busy CPU during a build is normal.

### Security

**D13. No command line and no environment of a process is read or
shown.** They often hold secrets. The view shows the process name, the
executable path, the PID, the owning user, the console, container or
service, the ports and the numbers. A process name and path come from any local user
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
popup window that shows the same tab, as the ADE's popups do today, with
its own page and socket like a **detached fence** (ADR-0051), to watch a
build on a second screen. There is
no rail icon. Charts use uPlot through `wb-chart.ts` (ADR-0106).

*Amendment (2026-12-25).* Detach moves the tab, as it does for a file and a
fence: the tab leaves the page, and it comes back with the last view of the
window when the window closes. It comes back as the last tab, and the active
tab stays active. "Expand" of a machine whose tab is detached brings its window
to the front. A reload of the page loses the link to the window, which stays
open: "Expand" then opens a tab. The view is in the URL of the window.

*Amendment (2026-12-26).* Performance shows, for each disk, the free space of
the volumes on it. The system names the disks of a volume
(`IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` on Windows, `/sys/dev/block` on Linux,
the parents of the media in IOKit on macOS). The first disk check of D12 runs
when the daemon starts, then every 60 s.

*Amendment (2026-12-26).* The load summary shows up to three disks, not only
the fullest: each with its full % and free space, in the order of the daemon.
A machine with more shows the three fullest and a button, `+5 disks`, that
shows all of them in the same place. A disk that is not shown is never fuller
than one that is. A disk whose space is not known shows "—" and the reason.

*Amendment (2026-12-27).* A disk shows the used, the whole and the free space
of each volume, or its own size when no volume of it is known. In WSL only the
disks that hold a volume of the distribution show: the virtual machine has the
disks of every distribution, of Docker Desktop and of its own system too. An
open disk image on macOS and a card reader with no card do not show. The disks
of a Btrfs volume come from `/sys/fs/btrfs`, because its device number names no
device.

*Amendment (2026-12-28).* The title of a disk is the volumes on it, `Disk C:`, as
in the load summary, and its own name (`sdd`, `Disk 0`) comes before its model. A
disk with no known volume keeps its own name as the title.

*Amendment (2026-12-27).* An interface shows its address, mask, gateway, IPv6
address, MAC address and link speed. They come from the `netdev` crate, one
list each 10 s (about 5 ms on Windows 11): it reads the three systems, and one
reader per system by hand would be a copy of it. The byte counters stay native
calls, because they are read each second. An interface with no address shows
only on request: a Mac has 15 of them for one in use. The name servers and the
MTU do not show: they are of the machine, or of no use to the operator.

A narrow tab (560px or less, such as on a phone) shows one thing at a time:
the list of items, then the chart of the item the operator taps, with a button
back to the list. It has no "Detach". The width of the tab decides, not the
device, so a narrow window does the same.

**D15. Top consumers is one flat table** of the 10 heaviest by CPU,
memory or I/O, with a "Belongs to" column (D4): a console, an engine
container, an operating system service, or "—". On Windows the I/O column is all I/O of the process
(files, network and devices) and is labeled "I/O"; a GPU column exists
only on Windows. On macOS a process of another user or of root shows "—"
for what the system does not let a user read.

**D16. Ports lists listening TCP sockets only,** with the address it
listens on (this machine only, or the whole network) and "Belongs to" by
D4. "Open" follows ADR-0105 D19: a link for a loopback port when the
browser runs on the same machine; otherwise "Copy address", until
ADR-0090 `port.preview` serves a peer.

*Amendment (2026-12-25).* Ports lists the UDP ports too: each socket with no
peer. The sockets of one port, protocol and process are one row, with every
address. A TCP row counts the open connections of the port, and each row has
the CPU, memory and I/O of its process, from the process table this view
already reads. The daemon marks the ports of the operating system, and the ADE
hides them until the person asks; a search looks in every port. A port is of
the system by its program (Windows: the Windows folder; macOS: `/System`,
`/usr/libexec`, `/usr/sbin`, `/sbin`) or by its user (Linux: a system
account). A port of a console or a container never is, and neither is a port
of a container engine, of the WSL relay or of PowerShell, which hold the port
of a program of the person. A port of root whose unit is not known (each UDP
port on Linux) is not hidden, because a container engine can hold it. "Open" is offered for a TCP port that is not of
the system and is not a known port of another protocol. Linux reads UDP from
`/proc`, because `sock_diag` needs a kernel module that WSL can lack. A peer of
an older version sends none of this, and its page shows every row.

## Consequences

- Issue #1430 consumes `meter` and builds no machine reader; its text and
  epic #1426 change before it is built. #1436 reuses D11.
  ARCHITECTURE §4, §5, §6, §7 and §9 change in the same commit as this
  ADR.
- macOS needs `objc2-io-kit` (new, of the `objc2` family that
  `ralphy-tray` already brings); Linux and Windows need `nvml-wrapper`
  for NVIDIA. The crate must use the `windows-sys` and `objc2` versions
  the workspace already has.
- What differs by platform shows as "—" with a tooltip: another user's
  I/O on Linux, root processes on macOS, the PID of a root socket on
  Linux, per-process GPU outside Windows, Intel GPUs on Linux.
- The machine module holds one always-running timer (D7, D12) with no
  page open.
- Unifying the start time (D3) fixes a latent fault: today a PID and a
  start time read in `pid.rs` cannot be compared with the registry's.

Slices, in order. Each builds the shared piece it first needs:

1. **1a. Local meter:** the crate with CPU, memory and the history; the
   `machine` channel with `meter`; the header meter and the load summary
   with CPU and memory.
2. **1b. Peer meters:** the shared peer subscription (D11).
3. **2. Warnings:** the memory state (D9), the disk check, two attention
   kinds and their Telegram message.
4. **3. Resources tab:** disks, network and charts; the sampler type with
   an interval per metric (D8). **3b.** The detached window.
5. **4. Top consumers:** the process reader and `StartTime` (D3), and the
   registry's "which console holds this process".
6. **5. Ports,** macOS last.
7. **6. GPU:** Windows, then NVIDIA on Linux, then macOS, then AMD.

## Considered options

- **The `sysinfo` crate.** Rejected again (ADR-0088, ADR-0105): it reads
  no ports, no memory state and no GPU, so native code is needed anyway,
  and its Windows process walk (Toolhelp32) measured 11–12 ms against
  7 ms.
- **A module in `ralphy-proc-util`, as ADR-0105 D14 said.** Rejected: core
  and every adapter use that crate and would build IOKit, PDH and NVML
  bindings they never call.
- **A module in `ralphy-daemon`.** Rejected: the readers are three
  platform implementations with fixtures and probes of their own, and a
  leaf crate keeps them testable without the daemon.
- **One component for process membership, idle consoles, containers and
  machine load.** Rejected: the four change for different reasons. They
  share a small core instead: the sampler type, the process snapshot, the
  memory state and the peer subscription.
- **One running sampler for the whole daemon.** Rejected: a 1 s chart
  would make every metric of every owner run every second, the 7 ms
  process table included.
- **The console of a process from its parent PIDs.** Rejected: the
  registry owns the fact, and a parent walk is wrong for a process that
  left its parent, an orphan, and a reused PID.
- **PDH "% Processor Utility" on Windows.** Rejected: Task Manager on
  the measured build shows time spent, and PDH would add a 0.5 s first
  query and a translated counter name for a number the operator does not
  see anywhere else.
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

## Compliance

- D2, D3: not checked by code yet: a new case in
  `core_and_adapters_keep_their_dependency_edges`
  (`crates/xtask/tests/crate_dependencies.rs`) makes `ralphy-machine` a
  leaf crate used only by `ralphy-daemon`; slice 1a adds it.
- D3 (`sysinfo`): checked by `cargo deny` once `deny.toml` `[bans]`
  lists `sysinfo`; slice 1a adds the line.
- D3 (one process walk): not checked by code yet: a ratchet that counts
  `CreateToolhelp32Snapshot` and `read_dir("/proc")` outside the
  `process` module is the candidate; slice 4 adds it.
- D4 (no parent-PID ownership): not checked by code: manual, reviewed in
  the PR.
- D5 (no spawned process): not checked by code yet: a ratchet that fails
  on `Command::new` in `crates/ralphy-machine/src` is the candidate.
- D10 (who may open `machine`): not checked by code: manual, reviewed in
  the PR.
- D13 (no command line or environment): not checked by code yet: a
  ratchet over `crates/ralphy-machine/src` and the `process` module for
  `cmdline`, `environ`, `KERN_PROCARGS2` and
  `ProcessCommandLineInformation` is the candidate.
- D1, D6, D7, D8, D9, D11, D12, D14, D15, D16: not checked by code: they
  are behavior, pinned by the tests of each slice.

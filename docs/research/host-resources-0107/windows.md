# Host resources on Windows without admin: what is cheap, what is not

Date: 2026-12-20. Question: which native calls can a non-admin user process
use to fill a "Resources" view like Task Manager's Performance tab, and what
does each call cost? This file checks the earlier claims that some items are
"expensive" or "need admin".

Labels: **MEASURED** (number from the probe on this machine), **DOCUMENTED**
(primary source: learn.microsoft.com or source code), **REPORTED**
(blog/forum).

## The machine and the probe

- Windows 11 Pro 10.0.26300, 12 logical CPUs, 32 GiB RAM, 2 physical disks,
  Wi-Fi. The user is not an administrator (`net session` fails) and is not in
  Performance Log Users.
- Load during the runs: **514–523 processes, ~9,800 threads, ~281,000
  handles, 143 running Win32 services**.
- Probe: `.ralphy/spikes/host-resources-probe-windows` (windows-sys 0.101,
  release build). `host-resources-probe-windows.exe 100` runs every probe;
  `... 100 check` runs the follow-up checks. Raw output: `run1.log`,
  `run1b.log`, `run2.log` in the same folder.
- Each probe runs 100 times (simple calls 1,000–10,000 times). The numbers
  are the average wall time and the average CPU time of the calling thread
  per call. The thread CPU clock ticks in 15.6 ms steps, so CPU numbers under
  ~100 us are rough. Work done in another process is not in the CPU column:
  RPC to the service manager, for example. The wall column includes it.
- The two full runs agree within ~15%.

## 1. Per-process network bytes

Earlier claim: "needs ETW, which needs admin". Result: **correct, with one
detail.** The group that allows it is Performance Log Users, not only admin.

- **MEASURED.** `StartTraceW` as the current user returns **5
  (ERROR_ACCESS_DENIED)** for each kind of session:
  - a private realtime session that would enable
    Microsoft-Windows-Kernel-Network;
  - "NT Kernel Logger" with `EVENT_TRACE_FLAG_NETWORK_TCPIP`;
  - a session with `EVENT_TRACE_SYSTEM_LOGGER_MODE`.
- **DOCUMENTED**
  ([StartTraceW](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew)):
  "Only users with administrative privileges, users in the Performance Log
  Users group, and services running as LocalSystem, LocalService,
  NetworkService can control event tracing sessions … Only users with
  administrative privileges and services running as LocalSystem can control
  an NT Kernel Logger session."
  - So a user in **Performance Log Users** could start a manifest-provider
    session (Kernel-Network) without being an admin.
  - Adding the user to that group needs an admin once. Microsoft warns that
    the group "can expose potentially sensitive system and application
    information"
    ([Controlling sessions](https://learn.microsoft.com/en-us/windows/win32/etw/controlling-event-tracing-sessions)).
  - The same page says developers "should avoid starting event tracing
    sessions on customer machines".
- **DOCUMENTED.** Resource Monitor uses a realtime ETW session (`WDC.<GUID>`)
  with Kernel-Network, Kernel-File, Kernel-Disk and Kernel-Process
  ([archived Microsoft blog](https://learn.microsoft.com/en-us/archive/blogs/yongrhee/how-to-pull-the-information-that-resource-monitor-resmon-exe-provides)).
- **DOCUMENTED (source).** System Informer's per-process disk and network
  data comes from a kernel ETW session with `DISK_IO | DISK_FILE_IO |
  NETWORK_TCPIP`. It starts that session only when the process is elevated
  ([etwmon.c](https://github.com/winsiderss/systeminformer/blob/master/plugins/ExtendedTools/etwmon.c)).
  The reference tool therefore shows no per-process network as non-admin.
- **REPORTED.** Task Manager's per-process Network column comes from the NDU
  driver (Network Data Usage, ndu.sys), the same driver that feeds SRUM
  ([thewindowsclub](https://www.thewindowsclub.com/task-manager-not-showing-network-usage-windows)).
  The interface Task Manager uses to read it is not public.
- **GetPerTcpConnectionEStats / SetPerTcpConnectionEStats**
  - **MEASURED.** `SetPerTcpConnectionEStats(TcpConnectionEstatsData,
    EnableCollection=1)` returns **5 (ACCESS_DENIED)**, even for a loopback
    connection that the probe itself owns.
  - **MEASURED.** `GetPerTcpConnectionEStats` works without admin. On this
    machine, **77 of 95** established IPv4 connections already had
    collection turned on, by a component I could not identify. No Task
    Manager, Resource Monitor or perfmon was running. One of them was the
    Ralphy daemon's own connection, which showed real byte counts. When
    collection is off, the returned counters are garbage. The probe read
    2.2 TB "in" on a new loopback socket.
  - **DOCUMENTED**
    ([Set…](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-setpertcpconnectionestats),
    [Get…](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getpertcpconnectionestats)):
    - Set "can only be called by a user logged on as a member of the
      Administrators group".
    - Without `EnableCollection`, Rod/Ros hold "meaningless random data".
  - Verdict: not a base for the feature. It needs an admin to turn it on, and
    an unknown component turned it on here. It covers TCP only, one connection
    at a time, and the bytes of closed connections are lost.
- **Other ways, all DOCUMENTED:**
  - [GetAttributedNetworkUsageAsync](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.connectionprofile.getattributednetworkusageasync)
    gives bytes per app. It needs the restricted capability
    `networkDataPlanProvisioning` (packaged apps), so it does not fit a daemon.
  - SRUM (`SRUDB.dat`) is a history about once an hour, not live. Reading it
    needs admin: REPORTED only,
    [Magnet Forensics](https://www.magnetforensics.com/blog/srum-forensic-analysis-of-windows-system-resource-utilization-monitor/).
  - [GetTcpStatisticsEx2](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-gettcpstatisticsex2)
    is for the whole machine only.
- **What is cheap instead (MEASURED)**
  - Bytes per interface: `GetIfTable2`. Connection count per PID:
    `GetExtendedTcpTable(OWNER_PID_ALL)`, **~0.31 ms** for 155 rows.
  - "Which process has many connections" is a cheap stand-in for "which
    process uses the network".

## 2. GPU: total, per process, memory, temperature

Earlier claim: "GPU is expensive / PDH is slow". Result: **wrong on this
machine. Both paths are cheap.**

- **PDH `\GPU Engine(*)\Utilization Percentage`**
  - **MEASURED.** **780 instances**; collect + read **~0.6 ms wall, ~0.5–1.0
    ms CPU**. Opening the query and adding the counter took 2.7–3.0 ms once.
  - This gives total and per-process GPU % in one call. The instance name
    holds the PID, LUID and engine type.
- **PDH GPU memory**
  - **MEASURED.** `\GPU Process Memory(*)\Dedicated Usage` (68 instances)
    and `\GPU Adapter Memory(*)\Dedicated Usage`: **~0.04 ms** per collect.
  - The instances include processes of other users: dwm.exe used 1.09 GB.
    No process handle is needed.
- **REPORTED / not found.** I found no measured report that "GPU Engine
  enumeration is slow" (the research agent searched for one). Instance count
  grows as processes × engines
  ([Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/5641645/how-to-get-the-special-process-gpu-usage-with-the-pdh-api)).
  At 780 instances it is still well under 1 ms here.
- **D3DKMTQueryStatistics** (what System Informer uses;
  [gpumon.c](https://github.com/winsiderss/systeminformer/blob/master/plugins/ExtendedTools/gpumon.c))
  - **MEASURED.** It works without admin for the adapter, segment and node
    queries.
  - The 39 node queries over 3 adapters take **~5.9 ms per poll** (~220 us
    per node), **10× slower than PDH** for the same data. Segments (GPU
    memory) take **3.4 us** for all of them: dedicated 4.4/24.2 GiB, shared
    0.3/98 GiB.
  - **MEASURED.** For per-process queries (`PROCESS_NODE`), a
    `PROCESS_QUERY_LIMITED_INFORMATION` handle always returns
    **0xC000000D (STATUS_INVALID_PARAMETER)**. With `PROCESS_QUERY_INFORMATION`
    the queries succeed, but only for processes the user can open with that
    right (own processes): 28 processes had GPU time.
  - **DOCUMENTED.** System Informer first tries `PROCESS_QUERY_INFORMATION`
    and falls back to the limited right
    ([procprv.c](https://github.com/winsiderss/systeminformer/blob/master/SystemInformer/procprv.c),
    lines 1377/1384).
  - **DOCUMENTED.** Microsoft marks D3DKMT_QUERYSTATISTICS "reserved for
    system use. Do not use."
    ([d3dkmthk](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-d3dkmt_querystatistics)).
  - Verdict: PDH is cheaper, covers all users, and is a supported interface.
- **Temperature**
  - **MEASURED.** `D3DKMTQueryAdapterInfo(KMTQAITYPE_ADAPTERPERFDATA)` on the
    adapter handle from `D3DKMTEnumAdapters2` returns **Temperature=477–486
    (deci-°C, so 47.7–48.6 °C)** and Power=57 (tenths of a percent). It
    needs no admin and costs one call.
  - The third adapter (no nodes) returns 0xC000000D.
  - **DOCUMENTED**
    ([D3DKMT_ADAPTER_PERFDATA](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_adapter_perfdata)):
    "1 = 0.1C". Drivers fill it from WDDM 2.4 onward. This is the value Task
    Manager shows as "GPU Temperature".
- **Duplicate adapters (MEASURED).** `D3DKMTEnumAdapters2` lists 3 LUIDs.
  Two of them (0x5cb20 and 0x126bc) return identical node and segment data:
  one GPU seen twice. PDH lists only one of them. A design that uses D3DKMT
  must remove the duplicate, for example by PCI bus/device id.
- **DXGI `QueryVideoMemoryInfo`** reports the calling process only
  ([doc](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-queryvideomemoryinfo)),
  so it does not help.
- **NVML** works for NVIDIA only and adds a vendor DLL. bottom uses it
  ([nvidia.rs](https://github.com/ClementTsang/bottom/blob/main/src/collection/gpu/nvidia.rs)).
  PDH covers every WDDM GPU.
- **DOCUMENTED.** sysinfo uses PDH GPU Engine plus DXGI
  ([gpu.rs](https://github.com/GuillaumeGomez/sysinfo/blob/main/src/windows/gpu.rs)).

## 3. Disk

- **Active time and bytes per physical disk, IOCTL path**
  - **MEASURED.** `CreateFileW("\\.\PhysicalDriveN", access 0)` +
    `IOCTL_DISK_PERFORMANCE` works as non-admin on both disks: **2.2 us for
    both disks** with the handles kept open.
  - Active time = `1 − ΔIdleTime/ΔQueryTime`. Over 1 s it read
    0.9–1.3% / 0.1–0.2%. PDH `% Idle Time` read 98.8–99.5% in the same kind
    of window, so the two agree.
  - **DOCUMENTED.** psutil, bottom and sysinfo all open the disk with access
    0 for this IOCTL
    ([psutil disk.c](https://github.com/giampaolo/psutil/blob/master/psutil/arch/windows/disk.c),
    [bottom bindings.rs](https://github.com/ClementTsang/bottom/blob/main/src/collection/disks/windows/bindings.rs),
    [sysinfo disk.rs](https://github.com/GuillaumeGomez/sysinfo/blob/main/src/windows/disk.rs)).
  - **REPORTED.** Task Manager "Active time" = 100 − `% Idle Time`
    ([oshi #1063](https://github.com/oshi/oshi/pull/1063)). No Microsoft
    page states the formula.
- **PDH PhysicalDisk**
  - **MEASURED.** `% Idle Time`, `Disk Read Bytes/sec` and `Disk Write
    Bytes/sec` for all disks: **~0.036 ms** per collect + read, and 13–15 ms
    once to open.
  - Both paths are cheap. The IOCTL path needs no PDH. PDH gives the
    `_Total` and the drive letters (instance "0 C:").
- **Per-process disk I/O**
  - **MEASURED.** `IO_COUNTERS` come free inside the process table (item 8).
    They mix file, network and device I/O. The top "I/O" process here was
    WUDFHost.exe with 2.9 TB, a user-mode driver host, not disk.
  - **DOCUMENTED.**
    [GetProcessIoCounters](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getprocessiocounters)
    counts "all I/O operations".
  - **MEASURED.** PDH `\Process(*)\IO Data Bytes/sec` is the same data and
    costs **~10 ms per collect** (517 instances), more than the process table
    itself. Do not use it.
  - The exact "disk only" value per process needs ETW Kernel-File or DiskIo
    (Resource Monitor, System Informer), which needs admin as in item 1.
  - Verdict: show IO_COUNTERS read+write bytes as "I/O". That is what bottom
    and sysinfo show
    ([bottom windows.rs](https://github.com/ClementTsang/bottom/blob/main/src/collection/processes/windows.rs)).

## 4. CPU: % Processor Utility versus time

- **DOCUMENTED**
  ([KB 3200459](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/cpu-usage-exceeds-100)):
  since Windows 8, Task Manager shows `Processor Information\% Processor
  Utility`. That value scales with frequency and turbo and can pass 100%.
- **REPORTED.** Windows 11 24H2 changed the Processes tab back to time-based
  CPU %. The Performance graphs reportedly still use Utility
  ([windowslatest](https://www.windowslatest.com/2025/05/26/windows-11-24h2s-task-manager-new-cpu-usage-formula-rolls-out-to-everyone)).
- **MEASURED** (3 × 1 s windows, 4 busy threads):

  | Source | Value |
  | --- | --- |
  | PDH % Processor Utility | **46–48%** |
  | PDH % Processor Time | **35–36%** |
  | `GetSystemTimes` busy | **35–36%** |

  `GetSystemTimes` matches `% Processor Time` exactly. Utility is ~1.3×
  higher because of turbo. Single cores showed up to 149% Utility.
- **MEASURED.** `CallNtPowerInformation(ProcessorInformation)` returns
  CurrentMhz = MaxMhz = 3501 all the time, so it cannot rebuild the Utility
  value.
- **Cost (MEASURED)**

  | Call | Wall time |
  | --- | --- |
  | `GetSystemTimes` | **4.5 us** (13.7 us in one run) |
  | `NtQuerySystemInformation(SystemProcessorPerformanceInformation)`, 12 cores | **3–9 us** |
  | PDH Processor Information(*), Utility + Time for 14 instances | **0.05–0.22 ms** per collect |

  PDH has a one-time open cost of **~510–525 ms**: the first PDH query in a
  process loads the counter providers.
- **Measured idle cost (2026-12-22, build 26300): 0.0022 % of one core.** Method: the
  probe `crates/ralphy-machine/tests/probe.rs` in release, the mean of 1,000
  `Reader::read(cpu + memory)` calls (109 µs each), divided by the 5 s between reads.
- **DOCUMENTED.** sysinfo uses PDH `% Idle Time`, which is time-based
  ([system.rs](https://github.com/GuillaumeGomez/sysinfo/blob/main/src/windows/system.rs)).
- Verdict: the D14 plan (GetSystemTimes) is cheap and correct as "% time". To
  match the Task Manager graph, PDH Utility is the only way. Its running cost
  is low; it pays half a second once. Showing time-based % with a note is
  also fine (80/20).

## 5. Listening ports, owning PID and service

- **MEASURED** (wall time per call):

  | Call | Rows | Wall time |
  | --- | --- | --- |
  | `GetExtendedTcpTable(OWNER_PID_LISTENER)`, v4 + v6 | 31 | **0.15 ms** |
  | `GetExtendedTcpTable(OWNER_PID_ALL)` | 155 | 0.31 ms |
  | `GetExtendedUdpTable(OWNER_PID)` | 99 | 0.17 ms |

  All work with no admin and no process handle.
- **Service name per port**
  - **MEASURED.** `TCP_TABLE_OWNER_MODULE_LISTENER` (0.08 ms) +
    `GetOwnerModuleFromTcpEntry` returned the **service name** without
    admin for 13 of 18 listeners, for example:
    - 135 → RpcSs
    - 49666 → Schedule
    - 49667 → EventLog
    - 49668 → Spooler
    - 5040 → CDPSvc
    - 2179 → vmms
    - 7257 → ralphy.exe

    18 lookups took 1.8 ms in total.
  - **MEASURED.** The 5 failures were rc 5 for lsass (1436), wininit (1264),
    services (1388) and two other protected processes (pids 10404, 5688).
  - **DOCUMENTED**
    ([GetOwnerModuleFromTcpEntry](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getownermodulefromtcpentry)):
    the name "can be … a service name (such as 'RPC')". For a non-admin it is
    empty for protected applications.
  - This is better than PID → EnumServicesStatusEx: it names the exact
    service inside a shared svchost (it reads the service tag of the
    connection).
- Verdict: cheap. Ports → PID (→ name from the process table) on each poll.
  Ports → service through the module call only when the user opens the
  ports list.

## 6. Service names for svchost PIDs

- **MEASURED.** `OpenSCManagerW(SC_MANAGER_ENUMERATE_SERVICE)`: **0.11
  ms**, works as non-admin.
- **MEASURED.** `EnumServicesStatusExW(SC_ENUM_PROCESS_INFO, SERVICE_WIN32,
  SERVICE_ACTIVE)`: **~0.47–0.49 ms wall**. Most of the work is RPC into
  services.exe.
  - **143 running services in 133 processes; only 5 processes host more
    than one service.** Modern Windows splits most svchost groups when RAM
    is above 3.5 GB, so PID → service is nearly 1:1.
- **DOCUMENTED**
  ([EnumServicesStatusExW](https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-enumservicesstatusexw),
  [service access rights](https://learn.microsoft.com/en-us/windows/win32/services/service-security-and-access-rights)):
  - Local authenticated users have SC_MANAGER_ENUMERATE_SERVICE.
  - A service whose DACL refuses SERVICE_QUERY_STATUS is "silently
    omitted".
- Verdict: cheap. Refresh it every 10–30 s or when a new PID appears, not on
  each tick.

## 7. Signals from events instead of polling

- **MEASURED.** `CreateMemoryResourceNotification(Low|High)` works as
  non-admin. Reading both states takes **0.6 us**, and the handles can be
  waited on, so they cost nothing while nothing changes. At 67–68% memory
  load: low=0, high=1.
- **DOCUMENTED**
  ([doc](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification)):
  a system-wide event with a dead band between the two states. The page
  gives no thresholds.
- **DOCUMENTED** (driver docs,
  [standard event objects](https://learn.microsoft.com/windows-hardware/drivers/kernel/standard-event-objects)):
  the kernel also names `\KernelObjects\LowCommitCondition`,
  `HighCommitCondition` and `MaximumCommitCondition`. Commit pressure is the
  real cause of "out of memory" errors on Windows.
  - **REPORTED** that a user process can open them
    ([SAP forum](https://sqlanywhere-forum.sap.com/questions/7626/dbsrv12-maximum-commit-condition-on-windows)).
    Not tested here.
- **MEASURED.** `GetPerformanceInfo` gives commit total and limit (on this
  machine 11.85 M of 14.92 M pages, **79% committed**), plus process,
  thread and handle counts, in **~40 us**.
- No event exists for CPU pressure (DOCUMENTED negative: none found). CPU
  needs polling. The poll costs 4.5 us.
- Verdict: an "alert" or attention flag on memory or commit pressure can
  come from waits, with zero polling cost.

## 8. Process table

- **MEASURED.** `NtQuerySystemInformation(SystemProcessInformation)` with a
  reused buffer: **6.4–7.0 ms wall and CPU** for 514–522 processes and ~9,800
  threads, using a 1.1 MiB buffer. Almost all of the time is in the kernel,
  which builds the per-thread entries.
- **MEASURED.** Toolhelp32 snapshot + iterate: **10.8–12.0 ms**, slower,
  with less data.
  - **DOCUMENTED.** sysinfo uses Toolhelp32 and then `OpenProcess` per
    process
    ([system.rs](https://github.com/GuillaumeGomez/sysinfo/blob/main/src/windows/system.rs)).
    That is a second reason ADR-0105 rejected it.
- **MEASURED.** NtQSI returned a name for **513 of 514** processes. Only the
  Idle process (pid 0) has none. Only **291–300** processes can be opened
  with `PROCESS_QUERY_LIMITED_INFORMATION`: System, Registry, smss, csrss,
  wininit, services, lsass and others are refused.
  - So names, CPU time, working set, private bytes, handle count and
    IO_COUNTERS for all processes come from the one NtQSI call, without
    OpenProcess.
  - **DOCUMENTED.** System Informer takes the name from the same buffer
    ([procprv.c line 1362](https://github.com/winsiderss/systeminformer/blob/master/SystemInformer/procprv.c)).
- **DOCUMENTED, not measured.** `SystemBasicProcessInformation` (Windows 11
  26100.4770+, and this machine is 26300) is "faster, consumes less memory,
  and doesn't need to synchronize timing data"
  ([NtQuerySystemInformation](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation)).
  It is worth a spike when the process table runs often.
- **MEASURED (2026-12-22).** `process::table()` of `ralphy-proc-util`, in
  release: the median of 20 reads after one warm-up read is **7.3–7.4 ms**
  for 515–517 processes (min 6.7 ms, max 9.1 ms, three runs). It parses
  names, times, memory and I/O from the same NtQSI buffer, so the parse adds
  little to the kernel call above.
- Cost in context: one table every 2 s is ~0.35% of one core, or ~0.03% of
  this 12-CPU machine. Read the table only while someone looks at the view.

## 9. Network interfaces

- **MEASURED.** `GetIfTable2`: **1.7–2.0 ms** for 69 rows. Most rows are
  filter or virtual interfaces. Only 7 had traffic: 6 are filter layers of
  the one Wi-Fi adapter.
- **MEASURED.** `GetIfTable2Ex(MibIfTableRaw)`: 1.4 ms.
- **MEASURED.** `GetIfEntry2` for the 7 chosen rows: **0.27 ms**.
- Verdict: cheap if the daemon enumerates once (filter out
  `FilterInterface` rows and keep the real hardware) and then polls
  `GetIfEntry2` per kept interface. Enumerate again when the interface list
  changes, for example with `NotifyIpInterfaceChange`.

## Summary

| Item | Best unprivileged approach | Cost per poll (this machine) | Privilege | Verdict |
| --- | --- | --- | --- | --- |
| CPU total | `GetSystemTimes` (% time) | 4.5 us | none | cheap |
| CPU like Task Manager (% Utility) | PDH `Processor Information(*)\% Processor Utility` | 0.05–0.22 ms (+0.5 s once) | none | cheap |
| CPU per core | `NtQSI(SystemProcessorPerformanceInformation)` | 3–9 us | none | cheap |
| Memory | `GlobalMemoryStatusEx` + `GetPerformanceInfo` (commit) | 1 us + 40 us | none | cheap |
| Memory pressure signal | `CreateMemoryResourceNotification` (wait) | ~0 (0.6 us per read) | none | cheap |
| Disk per physical disk (active %, bytes) | `IOCTL_DISK_PERFORMANCE`, access 0 (or PDH PhysicalDisk) | 2.2 us for 2 disks (PDH 0.04 ms) | none | cheap |
| Disk per process (true disk only) | ETW Kernel-File / DiskIo | — | admin / Performance Log Users | impossible without admin |
| I/O per process (all I/O mixed) | `IO_COUNTERS` from the process table | included in table | none | cheap |
| Network per interface | `GetIfEntry2` on chosen rows (`GetIfTable2` to enumerate) | 0.27 ms (2 ms full table) | none | cheap |
| Network per process (bytes) | ETW Kernel-Network; TCP EStats needs admin to enable | — | admin or Performance Log Users | impossible without admin |
| Network per process (stand-in) | connection count per PID, `GetExtendedTcpTable` | 0.31 ms | none | cheap |
| GPU total + per process % | PDH `GPU Engine(*)\Utilization Percentage` | 0.6 ms (780 instances) | none | cheap |
| GPU memory (total + per process) | PDH `GPU Adapter Memory` / `GPU Process Memory` | 0.04 ms | none | cheap |
| GPU temperature | `D3DKMTQueryAdapterInfo(ADAPTERPERFDATA)` | one call | none | cheap |
| Process table (top CPU, memory, I/O) | `NtQSI(SystemProcessInformation)` | 6.4–7 ms (520 procs) | none | moderate |
| Listening ports → PID | `GetExtendedTcpTable` / `GetExtendedUdpTable` OWNER_PID | 0.15 + 0.17 ms | none | cheap |
| Port → exact service name | `GetOwnerModuleFromTcpEntry` | ~0.1 ms per row | none (protected processes empty) | cheap |
| svchost PID → services | `EnumServicesStatusExW(SC_ENUM_PROCESS_INFO)` | 0.47 ms | none | cheap |

## Task Manager side by side (MEASURED, 2026-12-20)

Probe: `host-resources-probe-windows.exe 1 watch` (5 load phases of 0, 2,
6, 12 and 0 busy threads), with the Task Manager window captured in the
middle of each phase by `.ralphy/scripts/cpu-taskmgr-compare.ps1`.
Build 26300, after KB5064081. The machine had 20–90 % background load,
and Task Manager lags the probe by one to three seconds.

| Capture | Task Manager "Utilization" | `GetSystemTimes` / PDH % Processor Time in the 5 s before | PDH % Processor Utility in the same 5 s |
| --- | --- | --- | --- |
| 8 s | 64 % | 55–92 % (64.3 % at 6 s) | 72–113 % |
| 19 s | 55 % | 44–95 % (44.3 % and 62.7 % at 15–16 s) | 63–115 % |
| 31 s, 43 s | 100 % | 100 % | 120 % |

Task Manager's 64 % and 55 % are below every "% Processor Utility" value
of their windows and match the time-spent values. So Task Manager on
this build shows time spent, the number of `GetSystemTimes`, and the
earlier claim that it shows "% Processor Utility" is wrong for this
build.

## The daemon's own CPU with Performance open (MEASURED, 2026-12-23)

Script: `tests/browser/resources/measure_daemon_cpu_1455.py`. It starts a
release build of the daemon (`cargo build --release`, branch
`feat/1455-resources-tab`) on a scratch store, waits 10 s, and reads the
CPU time (user + system, psutil 7.2.2) of that daemon's PID over 60 s: first
with no page, then with one headless Chromium page that shows the Resources
tab of this machine on Performance, with CPU selected. Same machine as
above (12 logical processors). The clock of a process's CPU time ticks in
15.6 ms steps.

| Run | No page | Performance open | Socket frames to the page in the 60 s |
| --- | --- | --- | --- |
| 1 | 0.00 s = 0.00 % of one logical processor | 0.23 s = 0.39 % of one logical processor (0.033 % of the machine) | 282 |
| 2 | 0.05 s = 0.08 % of one logical processor | 0.11 s = 0.18 % of one logical processor (0.015 % of the machine) | 282 |

So with Performance open the daemon used about 0.2–0.4 % of one logical
processor, against 0–0.1 % with no page. A first run that waited with a
plain `time.sleep` in the script measured 0.08 %; it is not counted,
because that run could not show that the page received frames meanwhile.

## The daemon's own CPU with Top consumers open (MEASURED, 2026-12-23)

Script: `tests/browser/resources/measure_daemon_cpu_1455.py --view top`.
Same method and machine as the section above (release build, scratch store,
10 s wait, 60 s of the daemon's CPU time with psutil 7.2.2, 12 logical
processors, a headless Chromium page that shows the Top consumers sub-tab with
its rows on screen). The daemon reads the process table each 5 s while this
view is open.

| Run | No page | Top consumers open | Socket frames to the page in the 60 s |
| --- | --- | --- | --- |
| 1 | 0.06 s = 0.10 % of one logical processor | 0.23 s = 0.39 % of one logical processor (0.033 % of the machine) | 90 |
| 2 | 0.08 s = 0.13 % of one logical processor | 0.22 s = 0.36 % of one logical processor (0.030 % of the machine) | 90 |

**MEASURED.** With Top consumers open the daemon used about 0.4 % of one
logical processor (0.03 % of the machine), against about 0.1 % with no page.

# Host resources on Linux, unprivileged: research and measurements

Date: 2026-12-20. Scope: what a normal (non-root) user process can read on
Linux for a per-host "Resources" view, at near-zero cost. Machine CPU from
`/proc/stat` and memory from `/proc/meminfo` stay as ADR-0105 D14 says.

Labels: **MEASURED** (number + environment), **DOCUMENTED** (primary
source), **REPORTED** (secondary source).

Environment of every MEASURED claim, unless it says otherwise: WSL2,
distro Ubuntu-22.04, kernel `6.18.58.1-microsoft-standard-WSL2`, systemd 249,
iproute2 5.15, uid 1000 (in `sudo`, `adm`, `docker` groups, but no `sudo` used),
8 vCPU, 85 to 87 processes, cgroup v2 unified at `/sys/fs/cgroup`. WSL2 is a
Hyper-V VM: disks are virtual VHDs, the GPU is a paravirtual device
(`/dev/dxg`), and some PIDs live outside the distro (the WSL init, Docker
Desktop). Numbers on bare metal will differ.

Probe scripts and raw output:
`.ralphy/spikes/host-resources-probe-linux/` (`probe.py`, `probe2.py`,
`probe-output.txt`, `probe2-output.txt`).

---

## 1. Listening ports -> owner, without root

**The earlier claim ("needs `/proc/<pid>/fd`, so root") is only half true.**
The PID needs root. The *systemd unit* does not.

- MEASURED: `ss -ltnp` as uid 1000 shows `users:(("name",pid=…))` only for
  sockets of the same user (ralphy:7357, node:5174). Sockets of root and of
  `systemd-resolve` (uid 101) show no process.
- MEASURED: `/proc/1/fd` and `/proc/1/fdinfo` give `EACCES`; for all 51
  processes of other users, `/proc/<pid>/fd` gave `EACCES` (0 of 51 readable).
- MEASURED: `ss -ltne` (or `ss -ltn --cgroup`) as uid 1000 prints the
  **cgroup path of every socket, root sockets included**:
  `100.71.44.18:443 … cgroup:/system.slice/tailscaled.service`,
  `127.0.0.53:53 … uid:101 cgroup:/system.slice/systemd-resolved.service`,
  `127.0.0.1:7357 … cgroup:/user.slice/…/app.slice/ralphy-daemon.service`.
  The cgroup path of a systemd service *is* its unit name.
- MEASURED (raw netlink, `probe2.py`): one `NETLINK_SOCK_DIAG`
  `SOCK_DIAG_BY_FAMILY` dump of TCP v4+v6, all states, returned 56 sockets in
  **0.88 ms** (Python). 55 carried `INET_DIAG_CGROUP_ID` (attr 21) **without
  requesting it**; every LISTEN row had uid, inode and cgroup id. Mapping the
  id to a path: walk `/sys/fs/cgroup` once and key each directory by
  `stat().st_ino` (on cgroup2 the kernfs inode number is the cgroup id):
  47 dirs in **1.95 ms**. All listen ports mapped, except two.
- MEASURED: the two that did not map (`10.255.255.254:53`, `*:1433`) are in
  cgroups outside this distro's cgroup namespace (WSL init, Docker Desktop);
  `ss` prints `cgroup:unreachable:<id>` for them and "Failed to open cgroup2
  by ID" (`open_by_handle_at` needs `CAP_DAC_READ_SEARCH`). On a normal host
  this would only happen for other containers' namespaces.
- DOCUMENTED: the kernel emits `INET_DIAG_CGROUP_ID` unconditionally under
  `CONFIG_SOCK_CGROUP_DATA` (`net/ipv4/inet_diag.c`, v5.8:
  `nla_put_u64_64bit(skb, INET_DIAG_CGROUP_ID, cgroup_id(…))`). The attribute
  is in `include/uapi/linux/inet_diag.h` from **v5.8** (absent in v5.7).
  Patch: <https://lore.kernel.org/netdev/20200330081101.GA16030@yandex-team.ru/T/> ;
  source checked at <https://raw.githubusercontent.com/torvalds/linux/v5.8/net/ipv4/inet_diag.c>
- DOCUMENTED: `/proc/<pid>/fd` lookups call
  `ptrace_may_access(task, PTRACE_MODE_READ_FSCREDS)` (`fs/proc/fd.c`), so
  other users' processes need `CAP_SYS_PTRACE` (or root).
- Container sockets: a container's socket has the container's cgroup
  (`system.slice/docker-<id>.scope`, `libpod-<id>.scope`), which ADR-0105
  already knows how to name. Not measured here (no root container ran).
- Ubuntu 20.04 VPS: GA kernel 5.4 has no `INET_DIAG_CGROUP_ID` and Ubuntu
  20.04 uses the cgroup v1 hybrid layout (cgroup2 at
  `/sys/fs/cgroup/unified` with no controllers). There the best unprivileged
  answer is port + uid (from the same netlink dump or `/proc/net/tcp`). The
  HWE kernel 5.15 has the attribute, but on v1-hybrid the socket's v2 cgroup
  is still the systemd unit path (systemd places every unit in the unified
  tree too). REPORTED/inferred, not measured.

**Approach:** one sock_diag dump of LISTEN sockets (`states = 1<<10`) for TCP,
and UDP unconnected; uid + cgroup id per socket; cgroup id -> unit via a
cached `/sys/fs/cgroup` walk. PID + process name only for the daemon's own
user, from `/proc/<pid>/fd` of own processes (what `ss -p` does).

## 2. Per-process / per-service network bytes, without root

- DOCUMENTED: cgroup v2 has no network byte counters; the v1 `net_cls` and
  `net_prio` controllers only tag traffic and count nothing, and have no v2
  form (cgroup-v2.rst lists no net controller:
  <https://docs.kernel.org/admin-guide/cgroup-v2.html>).
- DOCUMENTED: `nethogs` needs `cap_net_admin,cap_net_raw` (libpcap) plus
  `cap_dac_read_search,cap_sys_ptrace` for process names
  (<https://github.com/raboof/nethogs> README, "Running without root").
  `bandwhich` needs `cap_sys_ptrace,cap_dac_read_search,cap_net_raw,cap_net_admin`
  (<https://github.com/imsnif/bandwhich> README, "setcap"). btop shows per
  interface only.
- MEASURED: `/proc/1/net/dev` is readable by uid 1000 (no ptrace check). It is
  per **network namespace**, so for a container in its own netns it gives the
  container's total traffic. It is not per process.
- MEASURED: systemd `IPIngressBytes` is `[no data]`: systemd's per-unit IP
  accounting (cgroup BPF, `IPAccounting=yes`) is off by default and only root
  turns it on.
- **New option, cheap and unprivileged:** the sock_diag dump with
  `INET_DIAG_INFO` returns full `struct tcp_info` for **every** socket,
  including root's. MEASURED: 16 root-owned sockets had full tcp_info; e.g. a
  tailscaled socket `bytes_acked 486899 bytes_received 895691`; `ss -tnie`
  shows the same as uid 1000. Summing `bytes_acked`/`bytes_received` by cgroup
  id and taking the delta between two samples gives **TCP throughput per
  systemd service / container**.
  Limits: TCP only (no UDP, so no QUIC/WireGuard/DNS); a socket that closes
  between two samples loses its last bytes (short HTTP calls are undercounted);
  needs kernel 5.8+ for the cgroup id (bytes fields are older, 4.1+ for
  `bytes_acked`/`bytes_received`, DOCUMENTED in `include/uapi/linux/tcp.h`).
  Cost scales with socket count: 0.9 ms for 56 sockets here; a server with
  10k sockets is in the tens of ms (estimate, not measured).
- Exact per-process bytes (all protocols) still need eBPF or packet capture,
  so root or `CAP_BPF`+`CAP_PERFMON`/`CAP_NET_RAW`.

## 3. GPU without root

- MEASURED (WSL2, RTX 3060, driver 610.57.01): `libnvidia-ml.so.1` is in
  `/usr/lib/wsl/lib`. Loaded with `dlopen` (ctypes) as uid 1000:
  `nvmlInit_v2` 46.5 ms once; `GetUtilizationRates` + `GetMemoryInfo`
  **0.53 ms per sample**; values 22 %, 2441 MiB of 12288 MiB.
  `nvidia-smi --query-gpu=…` gives name, util, memory, temperature 48 C,
  power 13.26 W in 139 ms (process start included).
- MEASURED: on WSL2 the NVML per-process lists
  (`GetComputeRunningProcesses_v3`, `GetGraphicsRunningProcesses_v3`) return
  0 processes while the GPU is at 15 to 22 %; `nvidia-smi pmon` shows `-`.
  The Windows host owns the scheduling, so per-process GPU is not available
  inside WSL.
- MEASURED: `/dev/dri/card0` in WSL is a `faux_driver` device with no
  `gpu_busy_percent`; `/dev/dxg` is the only real GPU path. No AMD/Intel
  metrics in WSL.
- DOCUMENTED: amdgpu exposes `gpu_busy_percent` and `mem_busy_percent` in
  sysfs (Documentation/gpu/amdgpu/thermal.rst) plus `mem_info_vram_used`;
  files are world-readable (REPORTED by common use; not measured, no AMD
  card here).
- DOCUMENTED: per-client GPU usage is in `/proc/<pid>/fdinfo/<fd>` keys
  `drm-engine-<name>: <ns>`, `drm-memory-*`, `drm-cycles-*`
  (Documentation/gpu/drm-usage-stats.rst, present from **v5.19**). nvtop:
  amdgpu process monitoring needs Linux 5.14+, Intel i915/xe 5.19+; discrete
  Intel VRAM needs `CAP_PERFMON` (<https://github.com/Syllo/nvtop> README).
- DOCUMENTED: fdinfo reads go through the same `ptrace_may_access` check as
  `fd` (`fs/proc/fd.c`), so per-process GPU via fdinfo works only for the
  daemon's own user's processes. For a developer this is usually the
  interesting set (their own builds, models, browsers).
- Intel: whole-GPU busy needs the i915 perf PMU; with
  `perf_event_paranoid=2` (MEASURED value here) that needs `CAP_PERFMON`.
  btop documents `setcap`/suid for Intel GPU
  (<https://github.com/aristocratos/btop> README). Unprivileged fallback: sum
  fdinfo of own processes, or show only frequency from sysfs.
- NVIDIA bare metal: NVML device metrics need no root (REPORTED, common use;
  WSL measurement agrees). Per-process list on bare metal is not measured here.

## 4. Disks

- DOCUMENTED (Documentation/admin-guide/iostats.rst): `/proc/diskstats`
  field 10 is "milliseconds spent doing I/Os"; "Since 5.0 this field counts
  jiffies when at least one request was started or completed". So
  `delta(field10) / delta(wall ms)` is **% active time**, the same idea as
  Task Manager "Active time". Fields 3 and 7 are sectors read/written (512 B).
- MEASURED: `/proc/diskstats` and `/sys/block/*/stat` are world-readable;
  WSL shows `sda…sdf` (virtual disks), `loop0..7`, `ram0..15`. Skip `ram*`,
  `loop*` with zero I/O, and partitions; map device to mount through
  `/proc/self/mountinfo` (major:minor).
- MEASURED: `/proc/1/io` gives `EACCES`; `/proc/<pid>/io` failed for 51 of 51
  other-user processes. It is ptrace-gated (proc(5): access mode
  `PTRACE_MODE_READ_FSCREDS`, <https://man7.org/linux/man-pages/man5/proc.5.html>).
  Per-process disk bytes: own user only.
- MEASURED: root `/sys/fs/cgroup/io.stat` is readable and lists
  `rbytes/wbytes/rios/wios` per device. Under `system.slice` and its units,
  `io.stat` is **absent** (ENOENT) because systemd enabled only
  `memory pids` in `system.slice/cgroup.subtree_control`. systemd enables the
  io controller only for units with `IOAccounting=yes` (default off).
- So per-service disk I/O is unprivileged where the io controller is
  enabled (containers under Docker/Podman usually have it; plain services
  usually not). Not a reliable default.

## 5. Services: unit of a process and per-unit CPU / memory

- MEASURED: `/proc/<pid>/cgroup` is readable for all 51 other-user
  processes (`0::/system.slice/cron.service`), so the unit of every process is
  known without root. Also `/proc/1/stat`, `/proc/1/status`,
  `/proc/1/cmdline` are readable; `/proc/1/environ`, `/proc/1/smaps_rollup`
  are not.
- MEASURED: for `system.slice`, `init.scope`, `systemd-journald.service`,
  `cron.service`, `tailscaled.service`: `cpu.stat`, `memory.current`,
  `pids.current`, `cpu.pressure`, `memory.pressure`, `io.pressure`,
  `cgroup.procs` are all readable by uid 1000. Example: tailscaled
  `usage_usec 1998081827`, `memory.current 68771840`.
- DOCUMENTED: `cpu.stat` "exists whether the controller is enabled or not"
  (cgroup-v2.rst, <https://docs.kernel.org/admin-guide/cgroup-v2.html>).
  `memory.current` exists where the memory controller is enabled; systemd
  enables memory accounting by default (MEASURED: `system.slice`
  subtree_control = `memory pids`).
- MEASURED: `systemd-cgtop -b -n1` works as uid 1000 (tasks and memory per
  unit). `systemctl show tailscaled -p CPUUsageNSec -p MemoryCurrent` works as
  uid 1000 over D-Bus; `IOReadBytes` = `2^64-1` (no io accounting).
- **This gives "which service consumes CPU/memory" with no process walk:**
  walk `/sys/fs/cgroup/system.slice/*.service` (and `*.scope`,
  `user.slice`), read `cpu.stat` and `memory.current`, delta `usage_usec`.
  47 cgroup dirs here.
- Ubuntu 20.04 (cgroup v1 hybrid, systemd 245): the same data is in
  `/sys/fs/cgroup/cpu,cpuacct/system.slice/<unit>/cpuacct.usage` and
  `/sys/fs/cgroup/memory/system.slice/<unit>/memory.usage_in_bytes`
  (v1 files are 0444; REPORTED/inferred, not measured). Needs a v1 branch or
  a "process walk grouped by `/proc/<pid>/cgroup`" fallback.

## 6. Pressure (PSI)

- MEASURED: `/proc/pressure/{cpu,memory,io}` exist and are `-rw-rw-rw-`;
  `/proc/pressure/irq` absent. Kernel config: `CONFIG_PSI=y`,
  `CONFIG_PSI_DEFAULT_DISABLED` not set.
- MEASURED: as uid 1000, a trigger with a **2 s window was accepted**; a
  0.5 s window gave `EINVAL`. A `some 20000 2000000` trigger on
  `/proc/pressure/cpu` fired `POLLPRI` **0.26 s** after 24 CPU burners started.
  So event-driven pressure alerts work unprivileged.
- MEASURED: a trigger on the own cgroup's `cpu.pressure`
  (`/sys/fs/cgroup/non-systemd/cpu.pressure`) gave `EACCES`: the file is
  owned by root; only delegated cgroups (e.g. `user@1000.service`) allow it.
- DOCUMENTED (kernel source history, checked per tag on
  github.com/torvalds/linux `kernel/sched/psi.c`):
  - v5.2 to v5.12: files created with mode 0 (0444): **unprivileged users
    cannot open them for write**, so no triggers. Reading works.
  - v5.13 to v6.3: mode 0666, but `psi_open` refuses a write open without
    `CAP_SYS_RESOURCE` (`EPERM`).
  - v6.4+: "Unprivileged users can only use 2s windows so that averages
    aggregation work is used, and no RT threads need to be spawned"
    (`if (!privileged && window_us % 2000000) return -EINVAL`). Commit
    "sched/psi: Allow unprivileged polling of N*2s period"
    (<https://lkml.rescloud.iu.edu/2304.0/05624.html>). Docs:
    "Unprivileged users can also create monitors, with the only limitation
    that the window size must be a multiple of 2s"
    (<https://docs.kernel.org/accounting/psi.html>).
- REPORTED: Ubuntu 20.04 kernels have PSI on by default (except s390x)
  (<https://bugs.launchpad.net/bugs/1876044>). So on the 20.04 VPS (5.4) PSI is
  **readable** (poll the `avg10` lines every sample) but triggers need root.
  Some vendor kernels (Oracle UEK) build with `CONFIG_PSI_DEFAULT_DISABLED=y`;
  `/proc/pressure` is then missing unless `psi=1` is on the command line.
- Per-unit PSI: `<unit>/cpu.pressure`, `memory.pressure`, `io.pressure` are
  readable unprivileged on cgroup v2 (MEASURED) — "which service is stalled".

## 7. Cost of a `/proc/<pid>/stat` walk

- MEASURED (Python 3.10, 85 processes): full walk of `/proc/*/stat`
  median **1.43 ms** (min 1.22, max 1.73, 20 runs), about 17 us per process.
  Reading `stat` + `io` + `cgroup` + `status` per process: median **4.96 ms**.
- Rust with a reused buffer would be several times faster (not measured).
  Linear scaling estimate: 1,000 processes is ~15 ms in Python, a few ms in
  Rust; at one sample every 2 s that is well under 1 % of one core.
- MEASURED: `/proc` is mounted without `hidepid`; with `hidepid=2` other
  users' PIDs would vanish (DOCUMENTED in proc(5)).
- `stat` gives utime/stime (CPU %), rss (memory) for every process. Disk
  bytes per process (`io`) only for own processes (item 4).

## 8. Other things the earlier analysis did not use

- `/proc/net/dev` (or `/sys/class/net/*/statistics/*_bytes`): per interface,
  world-readable; `/proc/<pid>/net/dev` gives per network namespace, so per
  container (MEASURED readable for pid 1).
- One sock_diag dump answers both "ports in use" and "TCP traffic per
  service" (items 1 and 2) in one call.
- cgroup `memory.stat`, `cpu.stat`, `*.pressure` of the root cgroup give the
  same machine totals as `/proc/stat`/`meminfo`/`/proc/pressure`; no need for
  a second source.

---

## Summary table

| Item | Best unprivileged approach | Min kernel | Cost (MEASURED in WSL unless noted) | Privilege | Verdict |
| --- | --- | --- | --- | --- | --- |
| CPU total + per core | `/proc/stat` | any | < 0.1 ms (one file) | none | cheap |
| Memory | `/proc/meminfo` | any | < 0.1 ms | none | cheap |
| Disk per device, bytes + % active | `/proc/diskstats` fields 3, 7, 10 | 5.0 for exact field 10 meaning | one file | none | cheap |
| Network per interface | `/proc/net/dev` or `/sys/class/net/*/statistics` | any | one file | none | cheap |
| Listening ports -> systemd unit / container | sock_diag dump (LISTEN) + `INET_DIAG_CGROUP_ID` + cgroupfs inode map | 5.8 (cgroup id); before: uid only | 0.9 ms dump (56 sockets) + 2 ms cgroup walk (cacheable) | none | cheap |
| Listening ports -> PID | `/proc/<pid>/fd` socket inodes | any | per process dir | own user only; root for others | cheap for own user; impossible without root for others |
| TCP bytes per service / container | sock_diag `INET_DIAG_INFO` tcp_info `bytes_acked/received`, summed by cgroup id, delta | 5.8 (cgroup id), 4.1 (bytes) | ~1 ms per 50 sockets; scales with socket count | none | moderate (TCP only, misses closed sockets) |
| Exact per-process network (all protocols) | eBPF / pcap | — | — | CAP_BPF/CAP_NET_RAW or root | impossible without root |
| Service CPU / memory / tasks | cgroup v2 `cpu.stat`, `memory.current`, `pids.current` per unit | 4.15+ (v2 cpu.stat), cgroup v2 layout | ~50 dirs, a few ms | none | cheap |
| Service disk I/O | cgroup `io.stat` per unit | v2 | cheap where present | none, but needs `IOAccounting=yes` (root config) | moderate (often absent) |
| Process -> service | `/proc/<pid>/cgroup` | any | part of the walk | none | cheap |
| Top processes CPU / memory | `/proc/*/stat` walk | any | 1.43 ms / 85 procs (Python) | none (unless `hidepid`) | cheap |
| Top processes disk | `/proc/<pid>/io` | any | part of walk | own user only | cheap for own user; impossible without root for others |
| PSI read (machine + per unit) | `/proc/pressure/*`, `<cgroup>/*.pressure` | 4.20 (PSI), CONFIG_PSI on | one file each | none | cheap |
| PSI trigger (event-driven) | `poll(POLLPRI)` on `/proc/pressure/*`, 2 s windows | 6.4 unprivileged; 5.13-6.3 CAP_SYS_RESOURCE; <5.13 root | fired in 0.26 s; no polling cost | none on 6.4+ | cheap on 6.4+; impossible without root before |
| GPU NVIDIA (device) | `dlopen("libnvidia-ml.so.1")` NVML | driver | 46 ms init once, 0.53 ms / sample | none | cheap |
| GPU NVIDIA per process | NVML running-process lists | driver | — | none (bare metal, not measured) | moderate; empty on WSL2 (MEASURED) |
| GPU AMD (device) | sysfs `gpu_busy_percent`, `mem_info_vram_used` | ~4.19+ (not verified) | one file | none | cheap (not measured) |
| GPU Intel (device) | i915/xe PMU | — | — | CAP_PERFMON | expensive / root; fallback: frequency only |
| GPU per process, AMD/Intel | `/proc/<pid>/fdinfo` `drm-engine-*` | 5.14 amdgpu, 5.19 i915 | per fd of each process | own user only | moderate (own user only) |
| GPU in WSL2 | NVML only (NVIDIA); nothing for AMD/Intel | WSL2 | as NVIDIA | none | cheap (NVIDIA device only) |

## Five surprising findings

1. `ss -ltne` as a normal user names the **systemd unit of root's listening
   sockets** (`tailscaled.service`, `systemd-resolved.service`): the kernel
   sends `INET_DIAG_CGROUP_ID` with every sock_diag row since 5.8, with no
   privilege check. "Port -> service" is cheap; only "port -> PID" needs root.
2. The same unprivileged sock_diag dump returns full `tcp_info` (byte
   counters) for **other users' sockets**, so TCP throughput per service or
   container is possible without eBPF or pcap.
3. PSI triggers are **unprivileged since 6.4** if the window is a multiple of
   2 s (measured: fired in 0.26 s in WSL 6.18). Before 6.4 they need
   `CAP_SYS_RESOURCE`, and before 5.13 the files are not even writable — so
   the Ubuntu 20.04 VPS must poll `avg10`.
4. Per-service CPU and memory are free: cgroup v2 `cpu.stat` exists even with
   the cpu controller off, and every unit's files are world-readable; but
   per-service **disk** is usually missing because systemd does not enable the
   io controller by default.
5. NVML works inside WSL2 without root (0.53 ms per sample, temperature and
   power too), but its per-process lists are **empty** in WSL2; and the
   Ubuntu 20.04 VPS uses the cgroup v1 hybrid layout, so the per-service code
   needs a v1 path or a process-walk fallback there.
